//! Between the tree and the screen: each window gets the size and place the tree says.

use sysdeck_compositor::output::Output;
use sysdeck_compositor::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use sysdeck_compositor::reexports::wayland_server::protocol::wl_surface::WlSurface;
use sysdeck_compositor::utils::{Logical, Point, Rectangle, SERIAL_COUNTER};
use sysdeck_compositor::wayland::shell::xdg::{ToplevelStateSet, ToplevelSurface};
use sysdeck_wm_tree::{Rect, Scene, WindowId};

use crate::framing::inside;
use crate::monitors::id_of;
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

    /// The surface of the window that has the keyboard, to follow what becomes of it.
    pub fn focused_surface(&self) -> Option<WlSurface> {
        let id = self.desktop.focused()?;
        Some(self.windows.get(&id)?.toplevel()?.wl_surface().clone())
    }

    pub fn add_window(&mut self, surface: ToplevelSurface) {
        let id = self.new_window_id();
        if let Err(refused) = self.desktop.open(id) {
            eprintln!("sysdeck-wm: a window was refused: {refused:?}");
            surface.send_close();
            return;
        }
        self.announce_window(id, &surface);
        let window = sysdeck_compositor::desktop::Window::new_wayland_window(surface);
        self.windows.insert(id, window);
        self.unseen.insert(id);
        self.arrange();
    }

    pub fn remove_window(&mut self, surface: &WlSurface) {
        let Some(id) = self.window_of(surface) else {
            return;
        };
        self.desktop.close(id);
        self.forget_window(id);
        self.ruling.forget(id);
        self.forget_dragged(id);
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

    /// What is seen now on every screen.
    pub fn scene(&self) -> Scene {
        let mut scene = Scene::default();
        for output in self.space.outputs() {
            let seen = self.scene_of(output);
            scene.windows.extend(seen.windows);
            scene.titles.extend(seen.titles);
        }
        scene
    }

    /// What is seen on one screen.
    pub fn scene_of(&self, output: &Output) -> Scene {
        let (Some(id), Some(screen)) = (id_of(output), self.area_of(output)) else {
            return Scene::default();
        };
        // A window that fills the screen covers what the bar keeps for itself.
        if let Some(whole) = self.desktop.place_fullscreen_on(id, screen, TITLE) {
            return whole;
        }
        self.work_area_of(output)
            .map(|area| self.desktop.place_on(id, area, TITLE))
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
        for output in self.space.outputs() {
            if let (Some(id), Some(area)) = (id_of(output), self.work_area_of(output)) {
                self.desktop.keep_within(id, area, TITLE);
            }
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
        // Who has the keys depends on who has the keyboard and what fills the screen.
        self.refresh_inhibitors();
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
