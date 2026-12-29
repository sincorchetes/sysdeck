//! The closed list of globals: what the greeter cannot start without, and nothing else. A test
//! connects and lists the registry, so a global that is added shows up as a failing test.

use wayland_protocols::xdg::shell::server::xdg_wm_base::XdgWmBase;
use wayland_server::DisplayHandle;
use wayland_server::protocol::{
    wl_compositor::WlCompositor, wl_output::WlOutput, wl_seat::WlSeat, wl_shm::WlShm,
};

use super::{Mode, State};

/// The globals and the version of each, which is what a client is offered.
///
/// Never offered, and not by omission: layer shell, any capture or screencopy, data control,
/// primary selection, virtual keyboard, input method, output management, session lock, security
/// context, Xwayland. There is no control socket (`docs/design/kiosk.md`).
pub const GLOBALS: [(&str, u32); 5] = [
    ("wl_compositor", 6),
    ("wl_output", 4),
    ("wl_seat", 7),
    ("wl_shm", 1),
    ("xdg_wm_base", 6),
];

/// Makes the globals of `GLOBALS`.
pub(super) fn create(handle: &DisplayHandle, _: Mode) {
    handle.create_global::<State, WlCompositor, ()>(6, ());
    handle.create_global::<State, WlOutput, ()>(4, ());
    handle.create_global::<State, WlSeat, ()>(7, ());
    handle.create_global::<State, WlShm, ()>(1, ());
    handle.create_global::<State, XdgWmBase, ()>(6, ());
}
