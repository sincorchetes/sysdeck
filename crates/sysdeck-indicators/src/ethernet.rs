//! The Ethernet indicator: whether a wired interface is connected, read from NetworkManager
//! like the Ethernet panel reads it.

use sysdeck_ethernet::indicator::{self, Status};

use crate::{
    state::{Ethernet, State},
    watcher::Server,
};

/// What the bar shows of the status: nothing when the machine has no wired interface. The
/// addresses are not read for the icon: the menu reads them when it is opened.
pub fn state_of(status: Option<Status>) -> Option<State> {
    status.map(|status| {
        State::Ethernet(if status.connected {
            Ethernet::Connected
        } else {
            Ethernet::Unplugged
        })
    })
}

fn read() -> Option<State> {
    state_of(indicator::status())
}

/// The real NetworkManager.
pub const NETWORK_MANAGER: Server = Server {
    read,
    follow: indicator::follow,
};

#[cfg(test)]
mod tests;
