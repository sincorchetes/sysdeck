//! `ext-data-control`, and `wlr-data-control` for the tools that only know that one: reading
//! and setting the clipboard with no window, the selection of the middle button too. Offered to
//! every program (the user's choice, `docs/design/compositor-protocols.md`): any of them can
//! read what is copied or selected, but those of a sandbox (`sandbox.rs`).

use smithay::reexports::wayland_server::DisplayHandle;
use smithay::wayland::selection::ext_data_control as ext;
use smithay::wayland::selection::primary_selection::PrimarySelectionState;
use smithay::wayland::selection::wlr_data_control as wlr;

use crate::sandbox::trusted;
use crate::state::State;

pub struct DataControl {
    ext: ext::DataControlState,
    wlr: wlr::DataControlState,
}

impl DataControl {
    pub fn new(display: &DisplayHandle, selected: &PrimarySelectionState) -> Self {
        Self {
            ext: ext::DataControlState::new::<State, _>(display, Some(selected), trusted),
            wlr: wlr::DataControlState::new::<State, _>(display, Some(selected), trusted),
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
