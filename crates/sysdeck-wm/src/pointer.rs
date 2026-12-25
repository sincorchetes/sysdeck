//! What games ask of the pointer: how far the mouse moved (`relative-pointer`) and keeping it
//! where it is or inside their window (`pointer-constraints`). Only for the window under the
//! pointer, so moving to another window or workspace gives the pointer back.

use sysdeck_compositor::backend::input::InputTime;
use sysdeck_compositor::input::pointer::{PointerHandle, RelativeMotionEvent};
use sysdeck_compositor::input::tablet::TabletSeatHandler;
use sysdeck_compositor::reexports::wayland_server::DisplayHandle;
use sysdeck_compositor::reexports::wayland_server::protocol::wl_surface::WlSurface;
use sysdeck_compositor::utils::{Logical, Point};
use sysdeck_compositor::wayland::cursor_shape::CursorShapeManagerState;
use sysdeck_compositor::wayland::fifo::FifoManagerState;
use sysdeck_compositor::wayland::fractional_scale::FractionalScaleManagerState;
use sysdeck_compositor::wayland::pointer_constraints::{
    PointerConstraint, PointerConstraintsHandler, PointerConstraintsState, with_pointer_constraint,
};
use sysdeck_compositor::wayland::relative_pointer::RelativePointerManagerState;
use sysdeck_compositor::wayland::tablet_manager::TabletManagerState;
use sysdeck_compositor::wayland::viewporter::ViewporterState;

use crate::state::State;

/// Held so their globals stay announced.
pub struct Extensions {
    _viewporter: ViewporterState,
    _fractional: FractionalScaleManagerState,
    _fifo: FifoManagerState,
    _relative: RelativePointerManagerState,
    _constraints: PointerConstraintsState,
    _tablets: TabletManagerState,
}

impl Extensions {
    pub fn new(display: &DisplayHandle) -> Self {
        Self {
            _viewporter: ViewporterState::new::<State>(display),
            _fractional: FractionalScaleManagerState::new::<State>(display),
            _fifo: FifoManagerState::new::<State>(display),
            _relative: RelativePointerManagerState::new::<State>(display),
            _constraints: PointerConstraintsState::new::<State>(display),
            _tablets: TabletManagerState::new::<State>(display),
        }
    }
}

impl State {
    /// `cursor-shape`: a program says the shape by name and we draw it from the theme.
    pub fn offer_cursor_shapes(&mut self) {
        // The global lives as long as the compositor.
        CursorShapeManagerState::new::<Self>(&self.display);
    }

    /// A mouse moved by `delta`, from where the pointer is. Returns where the pointer goes:
    /// `None` if a program keeps it where it is.
    pub fn moved_by(
        &mut self,
        to: Point<f64, Logical>,
        delta: Point<f64, Logical>,
        delta_unaccel: Point<f64, Logical>,
        time: InputTime,
    ) -> Option<Point<f64, Logical>> {
        let pointer = self.seat.get_pointer()?;
        let under = self.hit(pointer.current_location()).pointed();
        let motion = RelativeMotionEvent {
            delta,
            delta_unaccel,
            time,
        };
        pointer.relative_motion(self, under.clone(), &motion);
        let Some((pointed, origin)) = under else {
            return Some(to);
        };
        let surface = pointed.surface;
        let (locked, confined) = with_pointer_constraint(&surface, &pointer, |constraint| {
            match constraint.filter(|c| c.is_active()).as_deref() {
                Some(PointerConstraint::Locked(_)) => (true, false),
                Some(PointerConstraint::Confined(_)) => (false, true),
                None => (false, false),
            }
        });
        if locked {
            pointer.frame(self);
            return None;
        }
        // Confined: it moves only while it stays over the same surface.
        if confined
            && !self
                .hit(to)
                .surface
                .is_some_and(|(there, at)| there == surface && at == origin)
        {
            pointer.frame(self);
            return None;
        }
        Some(to)
    }

    /// Gives a program the constraint it asked for, once the pointer is over its surface.
    pub fn activate_constraint(&mut self) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        if let Some(focus) = pointer.current_focus() {
            activate(&focus.surface, &pointer);
        }
    }
}

fn activate(surface: &WlSurface, pointer: &PointerHandle<State>) {
    with_pointer_constraint(surface, pointer, |constraint| {
        if let Some(constraint) = constraint
            && !constraint.is_active()
        {
            constraint.activate();
        }
    });
}

/// `cursor-shape` also covers the tools of drawing tablets (`tablet.rs`).
impl TabletSeatHandler for State {
    type ToolFocus = WlSurface;
}

impl PointerConstraintsHandler for State {
    fn new_constraint(&mut self, surface: &WlSurface, pointer: &PointerHandle<Self>) {
        if pointer
            .current_focus()
            .is_some_and(|focus| &focus.surface == surface)
        {
            activate(surface, pointer);
        }
    }
}
