//! The clipboard, the middle-button selection and drag and drop: what a program may offer and take.

use sysdeck_compositor::input::Seat;
use sysdeck_compositor::input::dnd::{DnDGrab, DndGrabHandler, DndTarget, GrabType, Source};
use sysdeck_compositor::input::pointer::Focus;
use sysdeck_compositor::reexports::wayland_server::protocol::wl_surface::WlSurface;
use sysdeck_compositor::utils::{Logical, Point, Serial};
use sysdeck_compositor::wayland::selection::data_device::{
    DataDeviceHandler, DataDeviceState, WaylandDndGrabHandler,
};
use sysdeck_compositor::wayland::selection::primary_selection::clear_primary_selection;
use sysdeck_compositor::wayland::selection::{SelectionHandler, SelectionSource, SelectionTarget};

use crate::state::State;

impl SelectionHandler for State {
    type SelectionUserData = ();

    // `primary-selection off` of `wm.conf`: what a program selects is not offered to the middle
    // button, so there is nothing to paste with it.
    fn new_selection(
        &mut self,
        target: SelectionTarget,
        source: Option<SelectionSource>,
        seat: Seat<Self>,
    ) {
        let off = self.wmconf.conf().behavior().primary_selection_off;
        if refuses_primary(target, source.is_some(), off) {
            clear_primary_selection(&self.display, &seat);
        }
    }
}

/// Whether a new selection is refused: one of the middle button that is not an end of a
/// selection, while the setting is off. Clearing is not refused (it would never end).
fn refuses_primary(target: SelectionTarget, has_source: bool, off: bool) -> bool {
    target == SelectionTarget::Primary && has_source && off
}

impl DataDeviceHandler for State {
    fn data_device_state(&mut self) -> &mut DataDeviceState {
        &mut self.data_device
    }
}

impl DndGrabHandler for State {
    // A window carried by the drag stays where it is when the drag ends, however it ends.
    fn dropped(
        &mut self,
        _target: Option<DndTarget<'_, Self>>,
        _validated: bool,
        _seat: Seat<Self>,
        _location: Point<f64, Logical>,
    ) {
        self.finish_toplevel_drag();
    }

    fn cancelled(&mut self, _seat: Seat<Self>, _location: Point<f64, Logical>) {
        self.finish_toplevel_drag();
    }
}

impl WaylandDndGrabHandler for State {
    fn dnd_requested<S: Source>(
        &mut self,
        source: S,
        _icon: Option<WlSurface>,
        seat: Seat<Self>,
        serial: Serial,
        kind: GrabType,
    ) {
        let pointer = seat.get_pointer();
        let start = pointer.as_ref().and_then(|p| p.grab_start_data());
        match (kind, pointer, start) {
            (GrabType::Pointer, Some(pointer), Some(start)) => {
                let grab = DnDGrab::new_pointer(&self.display, start, source, seat);
                pointer.set_grab(self, grab, serial, Focus::Keep);
            }
            _ => source.cancel(),
        }
    }
}

#[cfg(test)]
mod primary_tests {
    use super::*;

    #[test]
    fn only_a_new_selection_of_the_middle_button_is_refused_and_only_while_it_is_off() {
        use SelectionTarget::{Clipboard, Primary};
        assert!(refuses_primary(Primary, true, true));
        assert!(!refuses_primary(Primary, true, false));
        assert!(
            !refuses_primary(Primary, false, true),
            "clearing is let through"
        );
        assert!(
            !refuses_primary(Clipboard, true, true),
            "Ctrl+C is not touched"
        );
    }
}
