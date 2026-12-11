//! `ext-data-control`, and `wlr-data-control` for the tools that only know that one: reading
//! and setting the clipboard with no window. Offered to every program (the user's choice,
//! `docs/design/compositor-protocols.md`): any of them can read what is copied.

use smithay::reexports::wayland_server::DisplayHandle;
use smithay::wayland::selection::ext_data_control as ext;
use smithay::wayland::selection::wlr_data_control as wlr;

use crate::state::State;

pub struct DataControl {
    ext: ext::DataControlState,
    wlr: wlr::DataControlState,
}

impl DataControl {
    pub fn new(display: &DisplayHandle) -> Self {
        Self {
            // The selection of the middle button is not offered.
            ext: ext::DataControlState::new::<State, _>(display, None, |_| true),
            wlr: wlr::DataControlState::new::<State, _>(display, None, |_| true),
        }
    }
}

impl ext::DataControlHandler for State {
    fn data_control_state(&mut self) -> &mut ext::DataControlState {
        &mut self.data_control.ext
    }
}

impl wlr::DataControlHandler for State {
    fn data_control_state(&mut self) -> &mut wlr::DataControlState {
        &mut self.data_control.wlr
    }
}
