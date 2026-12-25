//! Floating windows: which float on their own, the size they take and how the pointer moves
//! and resizes them. A program decides its size; we decide where it goes.

use std::time::Instant;

use sysdeck_compositor::desktop::Window;
use sysdeck_compositor::utils::{Logical, Point, Size};
use sysdeck_compositor::wayland::compositor::with_states;
use sysdeck_compositor::wayland::shell::xdg::{
    SurfaceCachedState, ToplevelSurface, XdgToplevelSurfaceData, dialog::ToplevelDialogHint,
};
use sysdeck_wm_tree::{Direction, Rect, WindowId};

use crate::framing::{around, inside, resized};
use crate::launcher::{self, is_launcher};
use crate::monitors::id_of;
use crate::probe::ResizeProbe;
use crate::state::State;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragKind {
    Move,
    Resize,
    /// A tiled window: the edges held, horizontal and vertical (`tile_resize.rs`).
    Tile(Option<Direction>, Option<Direction>),
}

/// A floating window held with a button of the pointer.
pub struct Drag {
    pub(crate) window: WindowId,
    pub(crate) kind: DragKind,
    pub button: u32,
    pub(crate) from: Point<f64, Logical>,
    pub(crate) area: Rect,
    /// The last size asked while the program had not answered the one before.
    pub(crate) wanted: Option<Size<i32, Logical>>,
    pub(crate) probe: ResizeProbe,
}

impl State {
    /// A window or one of its surfaces was committed.
    pub fn committed(&mut self, id: WindowId) {
        let Some(window) = self.windows.get(&id) else {
            return;
        };
        window.on_commit();
        let top = window.toplevel().cloned();
        if let Some(drag) = self.drag.as_mut().filter(|drag| drag.window == id) {
            drag.probe.answered();
            if drag.kind == DragKind::Resize {
                self.release_fifo_of(id);
            }
        }
        match top {
            Some(top) if !top.is_initial_configure_sent() => {
                self.float_if_dialog(id, &top, false);
                top.send_configure();
            }
            top => {
                // Some programs only say their limits along with their first picture.
                let drawn = !window_is_empty(self.windows.get(&id));
                if let Some(top) = top
                    && drawn
                    && self.unseen.remove(&id)
                {
                    self.float_if_dialog(id, &top, true);
                }
                self.fit_floating(id);
                self.ask_wanted(id);
            }
        }
    }

    /// A dialog is not tiled, nor is the launcher, and a rule of the user says otherwise.
    pub fn float_if_dialog(&mut self, window: WindowId, top: &ToplevelSurface, drawn: bool) {
        let ruled = self.apply_rules(window, top, drawn);
        let floats = ruled.unwrap_or_else(|| is_dialog(top) || is_launcher(top));
        if self.desktop.floating_area(window).is_some() || !floats {
            return;
        }
        self.desktop.float(window, Rect::default());
        // No size: the program chooses it. The launcher's follows the screen.
        let screen = self.work_area_for(window).filter(|_| is_launcher(top));
        let size = screen.map(|screen| launcher::size(top, screen.width, screen.height).into());
        // One that asked for the whole screen keeps the size of the screen.
        if !self.fills_its_screen(window) {
            top.with_pending_state(|state| state.size = size);
        }
        self.arrange();
    }

    /// The area of a floating window follows the size its program drew. The first time, it is
    /// put in the middle of the screen.
    pub(crate) fn fit_floating(&mut self, id: WindowId) {
        // The pointer decides the size of a window it resizes, until it is let go.
        let resized = self
            .drag
            .as_ref()
            .is_some_and(|drag| drag.window == id && drag.kind == DragKind::Resize);
        if resized {
            return;
        }
        // Filling the screen, what it draws says nothing of its size as a floating window.
        if self.fills_its_screen(id) {
            return;
        }
        let (Some(area), Some(screen)) = (self.desktop.floating_area(id), self.work_area_for(id))
        else {
            return;
        };
        let Some(drawn) = self.windows.get(&id).map(|window| window.geometry().size) else {
            return;
        };
        if drawn.w <= 0 || drawn.h <= 0 {
            return;
        }
        let (width, height) = around(drawn);
        if area.width == 0 {
            let centred = screen.centred(width, height);
            self.desktop.set_floating_area(id, centred);
            if (centred.width, centred.height) != (width, height) {
                self.ask_size(id, inside(centred));
            }
            self.arrange();
        } else {
            let followed = Rect {
                width: width.min(screen.width),
                height: height.min(screen.height),
                ..area
            };
            self.desktop.set_floating_area(id, followed);
        }
    }

    /// Makes the focused window float, or tiles it again.
    pub fn toggle_floating(&mut self) {
        let (Some(id), Some(screen)) = (self.desktop.focused(), self.work_area()) else {
            return;
        };
        let three_fifths = |side: u32| side.saturating_mul(3).checked_div(5).unwrap_or(0);
        let area = screen.centred(three_fifths(screen.width), three_fifths(screen.height));
        let floated = self.desktop.floating_area(id).is_some();
        self.desktop.toggle_floating(area);
        if !floated {
            self.ask_size(id, inside(area));
        }
    }

    pub fn start_drag(
        &mut self,
        window: WindowId,
        kind: DragKind,
        button: u32,
        from: Point<f64, Logical>,
    ) -> bool {
        let area = self.desktop.floating_area(window);
        self.drag = area.filter(|area| area.width > 0).map(|area| Drag {
            window,
            kind,
            button,
            from,
            area,
            wanted: None,
            probe: ResizeProbe::default(),
        });
        self.drag.is_some()
    }

    pub fn drag_to(&mut self, to: Point<f64, Logical>) {
        let started = Instant::now();
        if !self.resize_tiles(to) {
            self.move_dragged(to);
        }
        if let Some(drag) = &mut self.drag {
            drag.probe.handled(started);
        }
    }

    fn move_dragged(&mut self, to: Point<f64, Logical>) {
        let Some(drag) = &self.drag else {
            return;
        };
        let (window, kind, area) = (drag.window, drag.kind, drag.area);
        // A conversion from a float saturates.
        let (right, down) = ((to.x - drag.from.x) as i32, (to.y - drag.from.y) as i32);
        if self.desktop.floating_area(window).is_none() {
            return;
        }
        match kind {
            DragKind::Move => {
                let moved = Rect {
                    x: area.x.saturating_add(right),
                    y: area.y.saturating_add(down),
                    ..area
                };
                self.desktop.set_floating_area(window, moved);
                self.take_along(window, to);
            }
            DragKind::Tile(..) => return,
            DragKind::Resize => {
                let Some(screen) = self.work_area_for(window) else {
                    return;
                };
                let (frame, size) = resized(area, screen, right, down);
                // The frame follows the pointer now; the program catches up when it can.
                self.desktop.set_floating_area(window, frame);
                self.ask_during_drag(window, size);
            }
        }
        self.arrange();
    }

    /// A window dragged to another screen goes to what that screen shows.
    fn take_along(&mut self, window: WindowId, pointer: Point<f64, Logical>) {
        let Some(there) = self.output_at(pointer).and_then(id_of) else {
            return;
        };
        if self.desktop.output_of(window) == Some(there) || !self.desktop.focus_window(window) {
            return;
        }
        self.desktop.send_to_output(there);
        self.desktop.focus_window(window);
    }

    fn work_area_for(&self, window: WindowId) -> Option<Rect> {
        self.work_area_of(self.output_of_window(window)?)
    }

    fn fills_its_screen(&self, window: WindowId) -> bool {
        let screen = self.desktop.output_of(window);
        screen.and_then(|screen| self.desktop.fullscreen_on(screen)) == Some(window)
    }

    /// Asks a program for a size. It answers with what it draws.
    pub(crate) fn ask_size(&self, id: WindowId, size: Size<i32, Logical>) {
        let Some(top) = self.windows.get(&id).and_then(Window::toplevel) else {
            return;
        };
        top.with_pending_state(|state| state.size = Some(size));
        if top.is_initial_configure_sent() {
            top.send_pending_configure();
        }
    }
}

fn window_is_empty(window: Option<&Window>) -> bool {
    window.is_none_or(|window| window.geometry().size.is_empty())
}

/// A window with a parent, that said it is a dialog (`xdg-dialog`), or that cannot change its
/// size, as in i3.
fn is_dialog(top: &ToplevelSurface) -> bool {
    let (hint, fixed) = with_states(top.wl_surface(), |states| {
        let hint = states
            .data_map
            .get::<XdgToplevelSurfaceData>()
            .and_then(|data| data.lock().ok().map(|data| data.dialog_hint))
            .unwrap_or_default();
        let mut cached = states.cached_state.get::<SurfaceCachedState>();
        let limits = cached.current();
        (hint, is_fixed(limits.min_size, limits.max_size))
    });
    looks_like_a_dialog(top.parent().is_some(), hint, fixed)
}

fn looks_like_a_dialog(has_parent: bool, hint: ToplevelDialogHint, fixed: bool) -> bool {
    has_parent || hint != ToplevelDialogHint::Unknown || fixed
}

fn is_fixed(min: Size<i32, Logical>, max: Size<i32, Logical>) -> bool {
    min.w > 0 && min.h > 0 && min == max
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_is_a_dialog_with_a_parent_a_hint_or_a_size_that_cannot_change() {
        let none = ToplevelDialogHint::Unknown;
        assert!(!looks_like_a_dialog(false, none, false));
        assert!(looks_like_a_dialog(true, none, false));
        assert!(looks_like_a_dialog(false, none, true));
        assert!(looks_like_a_dialog(
            false,
            ToplevelDialogHint::Dialog,
            false
        ));
        assert!(looks_like_a_dialog(false, ToplevelDialogHint::Modal, false));
    }

    #[test]
    fn only_a_window_with_one_possible_size_is_fixed() {
        assert!(is_fixed((300, 200).into(), (300, 200).into()));
        assert!(!is_fixed((0, 0).into(), (0, 0).into()));
        assert!(!is_fixed((300, 200).into(), (600, 200).into()));
        assert!(!is_fixed((300, 0).into(), (300, 0).into()));
        assert!(!is_fixed((0, 200).into(), (0, 200).into()));
    }
}
