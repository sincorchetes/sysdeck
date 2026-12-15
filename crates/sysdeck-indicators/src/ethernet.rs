//! The Ethernet indicator: whether a wired interface is connected, read from NetworkManager
//! like the Ethernet panel reads it.

use sysdeck_ethernet::indicator::{self, View};

use crate::{
    state::{Ethernet, State},
    watcher::Server,
};

/// What the bar shows of the view: nothing when the machine has no wired interface.
pub fn state_of(view: Option<View>) -> Option<State> {
    view.map(|view| {
        let connected = view.wires.iter().any(|wire| wire.connected);
        State::Ethernet(if connected {
            Ethernet::Connected
        } else {
            Ethernet::Unplugged
        })
    })
}

fn read() -> Option<State> {
    state_of(indicator::read())
}

/// The real NetworkManager.
pub const NETWORK_MANAGER: Server = Server {
    read,
    follow: indicator::follow,
};

#[cfg(test)]
mod tests;
