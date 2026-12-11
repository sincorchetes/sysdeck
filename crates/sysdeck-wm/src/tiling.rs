//! Between the tree and the screen: each window gets the size and place the tree says.

use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, Rectangle, SERIAL_COUNTER};
use smithay::wayland::shell::xdg::{ToplevelStateSet, ToplevelSurface};
use sysdeck_wm_tree::{Rect, Scene, WindowId};

use crate::floating::inside;
use crate::state::State;

/// The room left around each window, where the focused one has its frame.
pub const BORDER: i32 = 2;
/// The height of a title bar.
pub const TITLE: u32 = 22;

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
        let window = smithay::desktop::Window::new_wayland_window(surface);
        self.windows.insert(id, window);
        self.unseen.insert(id);
        self.arrange();
    }

    pub fn remove_window(&mut self, surface: &WlSurface) {
        let Some(id) = self.window_of(surface) else {
            return;
        };
        self.desktop.close(id);
        self.unseen.remove(&id);
        if let Some(window) = self.windows.remove(&id) {
            self.space.unmap_elem(&window);
        }
        self.arrange();
    }

    /// A program asks to fill the screen, or to stop. It is answered whether or not anything
    /// changed, as the protocol asks; before its first commit the first answer says it.
    pub fn ask_fullscreen(&mut self, surface: &ToplevelSurface, wanted: bool) {
        if let Some(id) = self.window_of(surface.wl_surface()) {
            self.desktop.set_fullscreen(id, wanted);
            self.arrange();
        }
        if surface.is_initial_configure_sent() {
            surface.send_configure();
        }
    }

    pub fn screen_area(&self) -> Option<Rect> {
        let output = self.space.outputs().next()?;
        let area = self.space.output_geometry(output)?;
        Some(Rect {
            x: area.loc.x,
            y: area.loc.y,
            width: u32::try_from(area.size.w).ok()?,
            height: u32::try_from(area.size.h).ok()?,
        })
    }

    /// What is seen now, on the screen there is.
    pub fn scene(&self) -> Scene {
        // A window that fills the screen covers what the bar keeps for itself.
        let whole = self
            .screen_area()
            .and_then(|screen| self.desktop.place_fullscreen(screen, TITLE));
        if let Some(scene) = whole {
            return scene;
        }
        self.work_area()
            .map(|area| self.desktop.place(area, TITLE))
            .unwrap_or_default()
    }

    /// The window whose title bar is under a point.
    pub fn title_at(&self, point: Point<f64, Logical>) -> Option<WindowId> {
        self.scene()
            .titles
            .into_iter()
            .find(|title| tile(title.area).to_f64().contains(point))
            .map(|title| title.window)
    }

    /// Puts every window where the tree says, and gives the keyboard to the focused one. Called
    /// after any change of the tree or of the screen.
    pub fn arrange(&mut self) {
        self.close_menu();
        if let Some(area) = self.work_area() {
            self.desktop.keep_within(area, TITLE);
        }
        let placed = self.scene().windows;
        for (id, window) in &self.windows {
            if !placed.iter().any(|p| p.window == *id) {
                self.space.unmap_elem(window);
            }
        }
        for place in &placed {
            let Some(window) = self.windows.get(&place.window) else {
                continue;
            };
            let border = if place.fullscreen { 0 } else { BORDER };
            let inner = shrink(tile(place.area), border);
            if let Some(top) = window.toplevel() {
                // What a floating window goes back to after filling the screen.
                let floated = self.desktop.floating_area(place.window);
                let floated = floated.filter(|area| area.width > 0).map(inside);
                top.with_pending_state(|state| {
                    let filled = state.states.contains(xdg_toplevel::State::Fullscreen);
                    set(
                        &mut state.states,
                        xdg_toplevel::State::Fullscreen,
                        place.fullscreen,
                    );
                    set_tiled(&mut state.states, !place.floating && !place.fullscreen);
                    // A floating window keeps the size its program chose.
                    if !place.floating {
                        state.size = Some(inner.size);
                    } else if filled {
                        state.size = floated;
                    }
                });
            }
            self.space.map_element(window.clone(), inner.loc, false);
        }
        self.give_focus();
        self.needs_redraw = true;
    }

    pub fn give_focus(&mut self) {
        // A window that opens or closes behind the lock does not take the keyboard.
        if self.lock.is_locked() {
            return;
        }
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
        // While a password is being asked, whatever opens or moves does not take the keys.
        let surface = self.exclusive_surface().or(surface);
        if let Some(keyboard) = self.seat.get_keyboard() {
            keyboard.set_focus(self, surface, SERIAL_COUNTER.next_serial());
        }
    }
}

/// Tiled windows are told so: they do not draw their own shadows and corners.
fn set_tiled(states: &mut ToplevelStateSet, tiled: bool) {
    for edge in [
        xdg_toplevel::State::TiledLeft,
        xdg_toplevel::State::TiledRight,
        xdg_toplevel::State::TiledTop,
        xdg_toplevel::State::TiledBottom,
    ] {
        set(states, edge, tiled);
    }
}

fn set(states: &mut ToplevelStateSet, which: xdg_toplevel::State, on: bool) {
    if on {
        states.set(which);
    } else {
        states.unset(which);
    }
}

pub fn tile(area: Rect) -> Rectangle<i32, Logical> {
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
