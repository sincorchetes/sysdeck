//! The tooltip of an icon of the tray: when the pointer rests on one for a moment, a small
//! layer under it says what the app says. It takes no input, so the pointer goes through it.

use std::error::Error;
use std::time::Duration;

use smithay_client_toolkit::compositor::Region;
use smithay_client_toolkit::reexports::calloop::RegistrationToken;
use smithay_client_toolkit::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay_client_toolkit::reexports::client::protocol::{wl_output, wl_shm, wl_surface};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerSurface,
};
use sysdeck_canvas::Canvas;

use super::Bar;
use crate::picture::{HEIGHT, SLOT, Tip as Said};
use crate::tray;
use sysdeck_tray::Address;

/// How long the pointer rests before the tooltip shows, and how far it hangs from the bar.
const DELAY: Duration = Duration::from_millis(600);
const GAP: i32 = 4;

fn tip_of(words: &tray::Words) -> Said<'_> {
    Said {
        picture: words.picture.as_ref(),
        title: &words.title,
        text: &words.text,
    }
}

/// Where the pointer rests on the bar.
struct Resting {
    icon: usize,
    /// Which item, so that it is found again if others come or go before it.
    address: Address,
    output: wl_output::WlOutput,
    /// The left side of the icon and the width of the bar, in pixels of the screen.
    left: f32,
    width: f32,
    scale: u32,
}

struct Shown {
    layer: LayerSurface,
    size: (u32, u32),
    scale: u32,
    words: tray::Words,
    /// The compositor has said the layer is there.
    ready: bool,
}

#[derive(Default)]
pub struct Tip {
    resting: Option<Resting>,
    timer: Option<RegistrationToken>,
    shown: Option<Shown>,
}

impl Bar {
    /// The pointer is at `at` of `surface`: if it rests on an icon of the tray, its tooltip is
    /// to show after a moment.
    pub fn hover(&mut self, surface: &wl_surface::WlSurface, at: (f64, f64)) {
        let Some(strip) = self.strips.iter().find(|s| s.layer.wl_surface() == surface) else {
            return;
        };
        let Some(width) = strip.width else {
            return;
        };
        let icon = self.painter.icon_at(f64::from(width) - at.0);
        if icon == self.tip.resting.as_ref().map(|r| r.icon) {
            return;
        }
        let resting = icon.and_then(|icon| {
            Some(Resting {
                icon,
                address: self.tray.at(icon)?.address.clone(),
                output: strip.output.clone(),
                left: self.painter.icon_left(icon, width as f32),
                width: width as f32,
                scale: strip.scale,
            })
        });
        self.unhover();
        if resting.is_some() {
            let due = self
                .events
                .insert_source(Timer::from_duration(DELAY), |_, (), bar| {
                    bar.tip.timer = None;
                    bar.show_tip();
                    TimeoutAction::Drop
                });
            self.tip.timer = due.ok();
        }
        self.tip.resting = resting;
    }

    /// The pointer left the icon, or the bar, or pressed: no tooltip.
    pub fn unhover(&mut self) {
        if let Some(timer) = self.tip.timer.take() {
            self.events.remove(timer);
        }
        self.tip.resting = None;
        self.tip.shown = None;
    }

    /// What an item of the tray did: if the tooltip is up for it, it says what the item says now,
    /// or goes if the item did.
    pub fn tip_refresh(&mut self, address: &Address) {
        let (Some(resting), Some(shown)) = (&self.tip.resting, &self.tip.shown) else {
            return;
        };
        if resting.address != *address {
            return;
        }
        let now = self
            .tray
            .shown()
            .find(|item| item.address == *address)
            .and_then(tray::tip_words);
        match tray::refresh(&shown.words, now.as_ref()) {
            tray::Refresh::Drop => self.unhover(),
            tray::Refresh::Redo => self.show_tip(),
            tray::Refresh::Keep => {}
        }
    }

    /// The tooltip of the item the pointer rests on, as it is now.
    fn show_tip(&mut self) {
        let Some(resting) = &self.tip.resting else {
            return;
        };
        if self.menu.is_open() {
            return;
        }
        let Some(item) = self
            .tray
            .shown()
            .find(|item| item.address == resting.address)
        else {
            return;
        };
        let Some(words) = tray::tip_words(item) else {
            return;
        };
        let size = self.painter.tip_size(tip_of(&words));
        let (output, scale) = (resting.output.clone(), resting.scale);
        // Under the middle of the icon, as far in as the bar lets it.
        let middle = resting.left + (SLOT - size.0 as f32) / 2.0;
        let left = middle.clamp(0.0, (resting.width - size.0 as f32).max(0.0)) as i32;
        let layer = self.tip_layer(&output, size, left);
        self.tip.shown = Some(Shown {
            layer,
            size,
            scale,
            words,
            ready: false,
        });
    }

    fn tip_layer(&self, output: &wl_output::WlOutput, size: (u32, u32), left: i32) -> LayerSurface {
        let layer = self.layer_shell.create_layer_surface(
            &self.queue,
            self.compositor.create_surface(&self.queue),
            Layer::Overlay,
            Some("sysdeck-bar-tip"),
            Some(output),
        );
        layer.set_anchor(Anchor::TOP | Anchor::LEFT);
        layer.set_size(size.0, size.1);
        layer.set_margin(i32::try_from(HEIGHT).unwrap_or(0) + GAP, 0, 0, left);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        // An empty region: the pointer goes through to what is under.
        if let Ok(region) = Region::new(&self.compositor) {
            layer.set_input_region(Some(region.wl_region()));
        }
        layer.commit();
        layer
    }

    /// The compositor says the layer is there. Says whether it is the tooltip's.
    pub fn tip_configured(&mut self, layer: &LayerSurface) -> bool {
        let Some(shown) = self.tip.shown.as_mut().filter(|s| s.layer == *layer) else {
            return false;
        };
        shown.ready = true;
        self.dirty = true;
        true
    }

    pub fn tip_closed(&mut self, layer: &LayerSurface) -> bool {
        let is = self.tip.shown.as_ref().is_some_and(|s| s.layer == *layer);
        if is {
            self.tip.shown = None;
        }
        is
    }

    /// Draws the tooltip once the compositor has said it is there, and again when the colors
    /// change.
    pub fn draw_tip(&mut self) -> Result<(), Box<dyn Error>> {
        let Some(shown) = self.tip.shown.as_ref().filter(|s| s.ready) else {
            return Ok(());
        };
        let (width, height) = shown.size;
        let scale = shown.scale;
        let (wide, high) = (
            i32::try_from(width * scale)?,
            i32::try_from(height * scale)?,
        );
        let (buffer, pixels) =
            self.pool
                .create_buffer(wide, high, wide * 4, wl_shm::Format::Argb8888)?;
        let mut canvas = Canvas::scaled(pixels, width, scale);
        self.painter
            .tip(&mut canvas, shown.size, tip_of(&shown.words));
        let surface = shown.layer.wl_surface();
        surface.set_buffer_scale(i32::try_from(scale)?);
        buffer.attach_to(surface)?;
        surface.damage_buffer(0, 0, wide, high);
        surface.commit();
        Ok(())
    }
}
