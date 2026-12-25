//! `ext-data-control`, and `wlr-data-control` for the tools that only know that one: reading
//! and setting the clipboard with no window, the selection of the middle button too. Offered to
//! every program (the user's choice, `docs/design/compositor-protocols.md`): any of them can
//! read what is copied or selected, but those of a sandbox (`sandbox.rs`).

use sysdeck_compositor::reexports::wayland_server::DisplayHandle;
use sysdeck_compositor::wayland::selection::ext_data_control as ext;
use sysdeck_compositor::wayland::selection::primary_selection::PrimarySelectionState;
use sysdeck_compositor::wayland::selection::wlr_data_control as wlr;

use sysdeck_compositor::reexports::wayland_server::Client;

use crate::client::ClientState;
use crate::sandbox::trusted;
use crate::state::State;

/// Who may use the clipboard without a window: a program that is not of a sandbox and, if the
/// administrator says so (`policy.rs`), only the programs of the session.
fn allowed(client: &Client) -> bool {
    trusted(client)
        && (crate::policy::current().clipboard_managers
            || client
                .get_data::<ClientState>()
                .is_some_and(ClientState::is_session))
}

pub struct DataControl {
    ext: ext::DataControlState,
    wlr: wlr::DataControlState,
}

impl DataControl {
    pub fn new(display: &DisplayHandle, selected: &PrimarySelectionState) -> Self {
        Self {
            ext: ext::DataControlState::new::<State, _>(display, Some(selected), allowed),
            wlr: wlr::DataControlState::new::<State, _>(display, Some(selected), allowed),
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
