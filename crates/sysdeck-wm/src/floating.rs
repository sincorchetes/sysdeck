//! Floating windows: which float on their own, the size they take and how the pointer moves
//! and resizes them. A program decides its size; we decide where it goes.

use smithay::desktop::Window;
use smithay::utils::{Logical, Point, Size};
use smithay::wayland::compositor::with_states;
use smithay::wayland::shell::xdg::{SurfaceCachedState, ToplevelSurface};
use sysdeck_wm_tree::{Rect, WindowId};

use crate::launcher::{self, is_launcher};
use crate::monitors::id_of;
use crate::state::State;
use crate::tiling::{BORDER, TITLE};

/// The smallest a window can be made with the pointer.
const SMALLEST: i32 = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragKind {
    Move,
    Resize,
}

/// A floating window held with a button of the pointer.
pub struct Drag {
    pub(crate) window: WindowId,
    kind: DragKind,
    pub button: u32,
    from: Point<f64, Logical>,
    area: Rect,
    /// The last size asked while the program had not answered the one before.
    pub(crate) wanted: Option<Size<i32, Logical>>,
}

impl State {
    /// A window or one of its surfaces was committed.
    pub fn committed(&mut self, id: WindowId) {
        let Some(window) = self.windows.get(&id) else {
            return;
        };
        window.on_commit();
        match window.toplevel().cloned() {
            Some(top) if !top.is_initial_configure_sent() => {
                self.float_if_dialog(id, &top);
                top.send_configure();
            }
            top => {
                // Some programs only say their limits along with their first picture.
                let drawn = !window_is_empty(self.windows.get(&id));
                if let Some(top) = top
                    && drawn
                    && self.unseen.remove(&id)
                {
                    self.float_if_dialog(id, &top);
                }
                self.fit_floating(id);
                self.ask_wanted(id);
            }
        }
    }

    /// A dialog is not tiled, nor is the launcher.
    fn float_if_dialog(&mut self, window: WindowId, top: &ToplevelSurface) {
        let floats = is_dialog(top) || is_launcher(top);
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
    fn fit_floating(&mut self, id: WindowId) {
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
        });
        self.drag.is_some()
    }

    pub fn drag_to(&mut self, to: Point<f64, Logical>) {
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
            DragKind::Resize => {
                let Some(screen) = self.work_area_for(window) else {
                    return;
                };
                let size = inside(area);
                let limit = |length: u32| i32::try_from(length).unwrap_or(i32::MAX).max(SMALLEST);
                let width = size.w.saturating_add(right);
                let height = size.h.saturating_add(down);
                let size = (
                    width.clamp(SMALLEST, limit(screen.width)),
                    height.clamp(SMALLEST, limit(screen.height)),
                );
                self.ask_during_drag(window, size.into());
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

/// A window with a parent, or one that cannot change its size, as in i3.
fn is_dialog(top: &ToplevelSurface) -> bool {
    if top.parent().is_some() {
        return true;
    }
    with_states(top.wl_surface(), |states| {
        let mut cached = states.cached_state.get::<SurfaceCachedState>();
        let limits = cached.current();
        is_fixed(limits.min_size, limits.max_size)
    })
}

fn is_fixed(min: Size<i32, Logical>, max: Size<i32, Logical>) -> bool {
    min.w > 0 && min.h > 0 && min == max
}

/// The area a floating window takes when its program draws this size.
fn around(drawn: Size<i32, Logical>) -> (u32, u32) {
    let side = |length: i32| u32::try_from(length.saturating_add(BORDER.saturating_mul(2)));
    let width = side(drawn.w).unwrap_or(0);
    let height = side(drawn.h).unwrap_or(0).saturating_add(TITLE);
    (width, height)
}

/// The size asked of the program of a floating window of this area.
pub fn inside(area: Rect) -> Size<i32, Logical> {
    let side = |length: u32| {
        let length = i32::try_from(length).unwrap_or(i32::MAX);
        length.saturating_sub(BORDER.saturating_mul(2)).max(1)
    };
    (side(area.width), side(area.height.saturating_sub(TITLE))).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_window_with_one_possible_size_is_fixed() {
        assert!(is_fixed((300, 200).into(), (300, 200).into()));
        assert!(!is_fixed((0, 0).into(), (0, 0).into()));
        assert!(!is_fixed((300, 200).into(), (600, 200).into()));
        assert!(!is_fixed((300, 0).into(), (300, 0).into()));
    }

    #[test]
    fn the_size_asked_for_an_area_gives_that_area_back() {
        let drawn = Size::from((300, 200));
        let (width, height) = around(drawn);
        let area = Rect {
            x: 0,
            y: 0,
            width,
            height,
        };
        assert_eq!(inside(area), drawn);
        assert_eq!(inside(Rect::default()), Size::from((1, 1)));
    }
}
