//! The menu of an app of the tray as the bar shows it: a layer of its own over everything, as
//! large as the screen and clear but for the panels, so a press anywhere else closes it. It
//! takes the keyboard while it is open. The compositor gives no other way to put a menu over
//! the windows of a client of `layer-shell`.

use std::error::Error;

use sysdeck_canvas::Canvas;
use sysdeck_core::bar_indicators::Indicator;
use sysdeck_tray::Address;
use sysdeck_wayland::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerSurface};
use sysdeck_wayland::reexports::calloop::channel::Sender;
use sysdeck_wayland::reexports::wayland_client::protocol::{wl_output, wl_surface};
use sysdeck_wayland::seat::pointer::PointerEventKind;
use sysdeck_wayland::shm::PixelFormat;

use super::{Bar, Part};
use crate::menu::{Hit, Key, Open, Outcome, Shape};

mod fetch;
mod indicator;

pub use fetch::{Fetched, follow};

/// The largest screen, in pixels of its surface, a menu is drawn over: its buffer is as large.
const MOST_PIXELS: u64 = 64 << 20;
const WIDEST: u32 = 16_384;

/// A right click waits for the app to say its menu.
struct Pending {
    address: Address,
    output: wl_output::WlOutput,
    anchor: f32,
}

/// A click on an indicator waits for its menu.
struct Local {
    which: Indicator,
    output: wl_output::WlOutput,
    anchor: f32,
}

struct Shown {
    layer: LayerSurface,
    /// `None` until the compositor says how large.
    size: Option<(u32, u32)>,
    scale: u32,
    anchor: f32,
    open: Open,
    shape: Shape,
}

pub struct Menus {
    tell: Sender<Fetched>,
    pending: Option<Pending>,
    local: Option<Local>,
    shown: Option<Shown>,
}

impl Menus {
    pub fn new(tell: Sender<Fetched>) -> Self {
        Self {
            tell,
            pending: None,
            local: None,
            shown: None,
        }
    }

    /// A menu is shown or about to be.
    pub fn is_open(&self) -> bool {
        self.shown.is_some() || self.pending.is_some() || self.local.is_some()
    }

    fn surface(&self) -> Option<&wl_surface::WlSurface> {
        self.shown.as_ref().map(|s| s.layer.wl_surface())
    }
}

impl Bar {
    fn show_menu(&mut self, output: &wl_output::WlOutput, anchor: f32, open: Open) {
        let layer = self.layer_shell.create(
            self.compositor.create_surface(&self.queue),
            Some(output),
            Layer::Overlay,
            "sysdeck-bar-menu",
            Part::Menu,
            &self.queue,
        );
        layer.set_anchor(Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right);
        layer.set_size(0, 0);
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
        layer.commit();
        self.menu.shown = Some(Shown {
            layer,
            size: None,
            scale: 1,
            anchor,
            open,
            shape: Shape::default(),
        });
    }

    pub fn close_menu(&mut self) {
        self.menu.shown = None;
        self.menu.pending = None;
        self.menu.local = None;
    }

    /// The compositor says how large the menu's layer is.
    pub fn menu_configured(&mut self, size: (u32, u32)) {
        let Some(shown) = self.menu.shown.as_mut() else {
            return;
        };
        shown.size = Some((size.0.clamp(1, WIDEST), size.1.clamp(1, WIDEST)));
        self.dirty = true;
    }

    pub fn menu_rescale(&mut self, surface: &wl_surface::WlSurface, scale: u32) -> bool {
        let Some(shown) = self
            .menu
            .shown
            .as_mut()
            .filter(|s| s.layer.wl_surface() == surface)
        else {
            return false;
        };
        shown.scale = scale;
        self.dirty = true;
        true
    }

    /// Draws the menu again, where there is one and its size is known.
    pub fn draw_menu(&mut self) -> Result<(), Box<dyn Error>> {
        let Some(shown) = self.menu.shown.as_mut() else {
            return Ok(());
        };
        let Some((width, height)) = shown.size else {
            return Ok(());
        };
        let scale = shown.scale;
        if u64::from(width) * u64::from(height) * u64::from(scale * scale) > MOST_PIXELS {
            self.close_menu();
            return Ok(());
        }
        let (wide, high) = (
            i32::try_from(width * scale)?,
            i32::try_from(height * scale)?,
        );
        let mut pixels = self
            .pool
            .canvas(wide, high, wide * 4, PixelFormat::Argb8888)?;
        let mut canvas = Canvas::scaled(pixels.pixels_mut(), width, scale);
        let screen = (width as f32, height as f32);
        shown.shape = self
            .painter
            .menu(&mut canvas, &shown.open, screen, shown.anchor);
        let buffer = self.pool.submit(pixels, &self.queue)?;
        let surface = shown.layer.wl_surface();
        surface.set_buffer_scale(i32::try_from(scale)?);
        buffer.attach_to(surface);
        surface.damage_buffer(0, 0, wide, high);
        surface.commit();
        Ok(())
    }

    /// The pointer did something over the menu's layer. Says whether that is where it was.
    pub fn menu_pointer(
        &mut self,
        surface: &wl_surface::WlSurface,
        kind: &PointerEventKind,
        at: (f64, f64),
    ) -> bool {
        if self.menu.surface() != Some(surface) {
            return false;
        }
        let Some(shown) = self.menu.shown.as_mut() else {
            return true;
        };
        let hit = shown.shape.hit(at.0 as f32, at.1 as f32);
        let outcome = match (kind, hit) {
            (PointerEventKind::Motion { .. }, Hit::Entry { level, index }) => {
                shown.open.hover(level, index)
            }
            // A slider is moved a step by a press on its left half (down) or right half (up).
            (PointerEventKind::Press { .. }, Hit::Entry { level, index }) => {
                match shown.open.slider_at(level, index) {
                    Some(id) => Outcome::Adjust(id, shown.shape.side(level, at.0 as f32)),
                    None => shown.open.press(level, index),
                }
            }
            (PointerEventKind::Press { .. }, Hit::Outside) => Outcome::Close,
            _ => Outcome::Same,
        };
        self.menu_outcome(outcome);
        true
    }

    /// A key went down while the menu has the keyboard.
    pub fn menu_key(&mut self, key: Key) {
        let Some(shown) = self.menu.shown.as_mut() else {
            return;
        };
        let outcome = shown.open.key(key);
        self.menu_outcome(outcome);
    }
}
