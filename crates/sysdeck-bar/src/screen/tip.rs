//! The tooltip of an icon of the tray or of an indicator: when the pointer rests on one for a
//! moment, a small layer under it says what the app (or the indicator) says. It takes no input,
//! so the pointer goes through it.

use std::error::Error;
use std::time::Duration;

use sysdeck_canvas::Canvas;
use sysdeck_client_toolkit::compositor::Region;
use sysdeck_client_toolkit::reexports::calloop::RegistrationToken;
use sysdeck_client_toolkit::reexports::calloop::timer::{TimeoutAction, Timer};
use sysdeck_client_toolkit::reexports::client::protocol::{wl_output, wl_shm, wl_surface};
use sysdeck_client_toolkit::shell::WaylandSurface;
use sysdeck_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerSurface,
};

use super::Bar;
use crate::picture::{HEIGHT, SLOT, Tip as Said};
use crate::{indicators, tray};
use sysdeck_core::bar_indicators::Indicator;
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

/// What the pointer rests on: an item of the tray, which is found again by its address if others
/// come or go before it, or an indicator.
#[derive(Clone, PartialEq, Eq)]
enum Target {
    Tray(Address),
    Indicator(Indicator),
}

/// Where the pointer rests on the bar.
struct Resting {
    icon: usize,
    target: Target,
    output: wl_output::WlOutput,
    /// The width of the bar the pointer is on, in pixels of the screen.
    width: u32,
    scale: u32,
}

struct Shown {
    layer: LayerSurface,
    size: (u32, u32),
    scale: u32,
    words: tray::Words,
    /// Where the left side of the icon was when it was made.
    at: f32,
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
        let icon = self.painter.icon_at(width, at.0);
        if icon == self.tip.resting.as_ref().map(|r| r.icon) {
            return;
        }
        let resting = icon.and_then(|icon| {
            Some(Resting {
                icon,
                target: self.target_of(icon)?,
                output: strip.output.clone(),
                width,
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

    /// What the icon drawn `icon` is: the items of the tray come first, then the indicators.
    fn target_of(&self, icon: usize) -> Option<Target> {
        match icon.checked_sub(self.tray.shown().count()) {
            Some(nth) => Some(Target::Indicator(self.indicators.nth(nth)?.indicator())),
            None => Some(Target::Tray(self.tray.at(icon)?.address.clone())),
        }
    }

    /// What the item the pointer rests on says and where its icon is, as the bar was last drawn.
    fn resting_item(&self) -> Option<(tray::Words, f32)> {
        let resting = self.tip.resting.as_ref()?;
        let (icon, words) = match &resting.target {
            Target::Tray(address) => {
                let (at, item) = self
                    .tray
                    .shown()
                    .enumerate()
                    .find(|(_, item)| item.address == *address)?;
                (at, tray::tip_words(item)?)
            }
            Target::Indicator(which) => {
                let (nth, state) = self.indicators.find(*which)?;
                (self.tray.shown().count() + nth, indicators::words(state))
            }
        };
        Some((words, self.painter.icon_left(resting.width, icon)?))
    }

    /// To be called after the bar was drawn: the items may have said something else, or others
    /// may have come or gone and moved the icon, and the tooltip that is up says what its item
    /// says now, under where its icon is now, or goes if the item has nothing to say.
    pub fn tip_follow(&mut self) {
        let Some(shown) = &self.tip.shown else {
            return;
        };
        let now = self.resting_item();
        let now = now.as_ref().map(|(words, left)| (words, *left));
        match tray::refresh(&shown.words, shown.at, now) {
            tray::Refresh::Drop => self.unhover(),
            tray::Refresh::Redo => self.show_tip(),
            tray::Refresh::Keep => {}
        }
    }

    /// The tooltip of the item the pointer rests on, as it is now.
    fn show_tip(&mut self) {
        if self.menu.is_open() {
            return;
        }
        let Some((words, at)) = self.resting_item() else {
            return;
        };
        let Some(resting) = &self.tip.resting else {
            return;
        };
        let size = self.painter.tip_size(tip_of(&words));
        let (output, scale, width) = (resting.output.clone(), resting.scale, resting.width);
        // Under the middle of the icon, as far in as the bar lets it.
        let middle = at + (SLOT - size.0 as f32) / 2.0;
        let left = middle.clamp(0.0, (width as f32 - size.0 as f32).max(0.0)) as i32;
        let layer = self.tip_layer(&output, size, left);
        self.tip.shown = Some(Shown {
            layer,
            size,
            scale,
            words,
            at,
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
