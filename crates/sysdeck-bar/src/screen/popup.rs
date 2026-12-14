//! The menu of an app of the tray as the bar shows it: a layer of its own over everything, as
//! large as the screen and clear but for the panels, so a press anywhere else closes it. It
//! takes the keyboard while it is open. The compositor gives no other way to put a menu over
//! the windows of a client of `layer-shell`.

use std::error::Error;
use std::thread;

use futures_lite::future::block_on;
use smithay_client_toolkit::reexports::calloop::LoopHandle;
use smithay_client_toolkit::reexports::calloop::channel::{self, Event, Sender};
use smithay_client_toolkit::reexports::client::protocol::{wl_output, wl_shm, wl_surface};
use smithay_client_toolkit::seat::pointer::PointerEventKind;
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerSurface,
};
use sysdeck_canvas::Canvas;
use sysdeck_tray::{Action, Address, Entry};

use super::Bar;
use crate::menu::{Hit, Key, Open, Outcome, Shape};
use crate::tray;

/// The largest screen, in pixels of its surface, a menu is drawn over: its buffer is as large.
const MOST_PIXELS: u64 = 64 << 20;
const WIDEST: u32 = 16_384;

/// What the thread that asks an app for its menu says.
pub struct Fetched {
    address: Address,
    path: String,
    root: Option<Entry>,
}

/// A right click waits for the app to say its menu.
struct Pending {
    address: Address,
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
    shown: Option<Shown>,
}

impl Menus {
    pub fn new(tell: Sender<Fetched>) -> Self {
        Self {
            tell,
            pending: None,
            shown: None,
        }
    }

    fn surface(&self) -> Option<&wl_surface::WlSurface> {
        self.shown.as_ref().map(|s| s.layer.wl_surface())
    }
}

/// Takes what the threads that ask for menus say.
pub fn follow(
    events: &LoopHandle<'static, Bar>,
    fetched: channel::Channel<Fetched>,
) -> Result<(), Box<dyn Error>> {
    events.insert_source(fetched, |event, (), bar| {
        if let Event::Msg(fetched) = event {
            bar.menu_arrived(fetched);
        }
    })?;
    Ok(())
}

impl Bar {
    /// A right click on an item that has a menu: the app is asked for it, and it is shown when
    /// it answers. `anchor` is where the icon is.
    pub fn ask_menu(
        &mut self,
        address: &Address,
        path: &str,
        output: &wl_output::WlOutput,
        anchor: f32,
    ) {
        let Some(bus) = self.bus.clone() else {
            return;
        };
        self.menu.shown = None;
        self.menu.pending = Some(Pending {
            address: address.clone(),
            output: output.clone(),
            anchor,
        });
        let (tell, address, path) = (self.menu.tell.clone(), address.clone(), path.to_owned());
        thread::spawn(move || {
            let root = block_on(sysdeck_tray::fetch_menu(&bus, &address, &path));
            let _ = tell.send(Fetched {
                address,
                path,
                root,
            });
        });
    }

    /// The app said its menu, or that it has none: then it is asked to show its own.
    fn menu_arrived(&mut self, fetched: Fetched) {
        let Some(pending) = self.menu.pending.take() else {
            return;
        };
        if pending.address != fetched.address {
            self.menu.pending = Some(pending);
            return;
        }
        match fetched.root.filter(|root| !root.children.is_empty()) {
            Some(root) => {
                let open = Open::new(fetched.address, fetched.path, root);
                self.show_menu(&pending.output, pending.anchor, open);
            }
            None => self.ask_context_menu(&pending.address),
        }
    }

    fn ask_context_menu(&self, address: &Address) {
        if let Some(bus) = &self.bus {
            tray::ask(bus, address, Action::ContextMenu, (0, 0));
        }
    }

    fn show_menu(&mut self, output: &wl_output::WlOutput, anchor: f32, open: Open) {
        let layer = self.layer_shell.create_layer_surface(
            &self.queue,
            self.compositor.create_surface(&self.queue),
            Layer::Overlay,
            Some("sysdeck-bar-menu"),
            Some(output),
        );
        layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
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
    }

    /// The compositor says how large the menu's layer is. Says whether it is that layer.
    pub fn menu_configured(&mut self, layer: &LayerSurface, size: (u32, u32)) -> bool {
        let Some(shown) = self.menu.shown.as_mut().filter(|s| s.layer == *layer) else {
            return false;
        };
        shown.size = Some((size.0.clamp(1, WIDEST), size.1.clamp(1, WIDEST)));
        self.dirty = true;
        true
    }

    pub fn menu_closed(&mut self, layer: &LayerSurface) -> bool {
        let is = self.menu.shown.as_ref().is_some_and(|s| s.layer == *layer);
        if is {
            self.close_menu();
        }
        is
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
        let (buffer, pixels) =
            self.pool
                .create_buffer(wide, high, wide * 4, wl_shm::Format::Argb8888)?;
        let mut canvas = Canvas::scaled(pixels, width, scale);
        let screen = (width as f32, height as f32);
        shown.shape = self
            .painter
            .menu(&mut canvas, &shown.open, screen, shown.anchor);
        let surface = shown.layer.wl_surface();
        surface.set_buffer_scale(i32::try_from(scale)?);
        buffer.attach_to(surface)?;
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
            (PointerEventKind::Press { .. }, Hit::Entry { level, index }) => {
                shown.open.press(level, index)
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

    fn menu_outcome(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Same => {}
            Outcome::Changed => self.dirty = true,
            Outcome::Close => self.close_menu(),
            Outcome::Click(id) => {
                if let (Some(bus), Some(shown)) = (&self.bus, &self.menu.shown) {
                    sysdeck_tray::click_menu(bus, &shown.open.address, &shown.open.path, id);
                }
                self.close_menu();
            }
        }
    }
}
