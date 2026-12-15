//! The Wi-Fi indicator: the radio and the link of the first Wi-Fi interface, read from
//! NetworkManager like the Wi-Fi panel reads it.

use sysdeck_wifi::indicator::{self, Link, Radio, Status};

use crate::{
    state::{State, Wifi},
    watcher::Server,
};

/// What the bar shows of the status: nothing when the machine has no Wi-Fi interface. The
/// networks in range are not read for the icon: the menu reads them when it is opened.
pub fn state_of(status: Option<Status>) -> Option<State> {
    status.map(|status| {
        State::Wifi(match (status.radio, status.link) {
            (Radio::Off | Radio::Blocked, _) => Wifi::Off,
            (Radio::On, Link::Connected) => Wifi::Connected,
            (Radio::On, Link::Connecting | Link::Disconnected) => Wifi::Disconnected,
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
