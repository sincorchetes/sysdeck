//! Between the tree and the screen: each window gets the size and place the tree says.

use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Rectangle, SERIAL_COUNTER};
use smithay::wayland::shell::xdg::ToplevelSurface;
use sysdeck_wm_tree::{Rect, WindowId};

use crate::state::State;

/// The room left around each window, where the focused one has its frame.
pub const BORDER: i32 = 3;

impl State {
    pub fn window_of(&self, surface: &WlSurface) -> Option<WindowId> {
        self.windows
            .iter()
            .find(|(_, window)| {
                window
                    .toplevel()
                    .is_some_and(|top| top.wl_surface() == surface)
            })
            .map(|(id, _)| *id)
    }

    pub fn add_window(&mut self, surface: ToplevelSurface) {
        let id = self.new_window_id();
        if let Err(refused) = self.desktop.open(id) {
            eprintln!("sysdeck-wm: a window was refused: {refused:?}");
            surface.send_close();
            return;
        }
        surface.with_pending_state(|state| {
            // Tiled windows do not draw their own shadows and corners.
            for edge in [
                xdg_toplevel::State::TiledLeft,
                xdg_toplevel::State::TiledRight,
                xdg_toplevel::State::TiledTop,
                xdg_toplevel::State::TiledBottom,
            ] {
                state.states.set(edge);
            }
        });
        let window = smithay::desktop::Window::new_wayland_window(surface);
        self.windows.insert(id, window);
        self.arrange();
    }

    pub fn remove_window(&mut self, surface: &WlSurface) {
        let Some(id) = self.window_of(surface) else {
            return;
        };
        self.desktop.close(id);
        if let Some(window) = self.windows.remove(&id) {
            self.space.unmap_elem(&window);
        }
        self.arrange();
    }

    fn screen_area(&self) -> Option<Rect> {
        let output = self.space.outputs().next()?;
        let area = self.space.output_geometry(output)?;
        Some(Rect {
            x: area.loc.x,
            y: area.loc.y,
            width: u32::try_from(area.size.w).ok()?,
            height: u32::try_from(area.size.h).ok()?,
        })
    }

    /// Where the focused window's tile is, frame included.
    pub fn focused_tile(&self) -> Option<Rectangle<i32, Logical>> {
        let placed = self.desktop.place(self.screen_area()?);
        placed.into_iter().find(|p| p.focused).map(|p| tile(p.area))
    }

    /// Puts every window where the tree says, and gives the keyboard to the focused one. Called
    /// after any change of the tree or of the screen.
    pub fn arrange(&mut self) {
        let Some(area) = self.screen_area() else {
            return;
        };
        let placed = self.desktop.place(area);
        for (id, window) in &self.windows {
            if !placed.iter().any(|p| p.window == *id) {
                self.space.unmap_elem(window);
            }
        }
        for place in &placed {
            let Some(window) = self.windows.get(&place.window) else {
                continue;
            };
            let inner = shrink(tile(place.area), BORDER);
            if let Some(top) = window.toplevel() {
                top.with_pending_state(|state| state.size = Some(inner.size));
            }
            self.space.map_element(window.clone(), inner.loc, false);
        }
        self.give_focus();
        self.needs_redraw = true;
    }

    fn give_focus(&mut self) {
        let focused = self.desktop.focused();
        let mut surface = None;
        for (id, window) in &self.windows {
            let active = Some(*id) == focused;
            window.set_activated(active);
            if let Some(top) = window.toplevel() {
                if active {
                    surface = Some(top.wl_surface().clone());
                }
                // Not before the first one, which answers the client's first commit.
                if top.is_initial_configure_sent() {
                    top.send_pending_configure();
                }
            }
        }
        if let Some(keyboard) = self.seat.get_keyboard() {
            keyboard.set_focus(self, surface, SERIAL_COUNTER.next_serial());
        }
    }
}

fn tile(area: Rect) -> Rectangle<i32, Logical> {
    let side = |length: u32| i32::try_from(length).unwrap_or(i32::MAX);
    Rectangle::new(
        (area.x, area.y).into(),
        (side(area.width), side(area.height)).into(),
    )
}

/// The rectangle with `by` taken from each side, never smaller than one pixel.
fn shrink(area: Rectangle<i32, Logical>, by: i32) -> Rectangle<i32, Logical> {
    let both = by.saturating_mul(2);
    Rectangle::new(
        (area.loc.x.saturating_add(by), area.loc.y.saturating_add(by)).into(),
        (
            area.size.w.saturating_sub(both).max(1),
            area.size.h.saturating_sub(both).max(1),
        )
            .into(),
    )
}
