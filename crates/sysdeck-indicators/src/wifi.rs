//! The Wi-Fi indicator: the radio and the link of the first Wi-Fi interface, read from
//! NetworkManager like the Wi-Fi panel reads it.

use sysdeck_wifi::indicator::{self, Link, Radio, View};

use crate::{
    state::{State, Wifi},
    watcher::Server,
};

/// What the bar shows of the view: nothing when the machine has no Wi-Fi interface.
pub fn state_of(view: Option<View>) -> Option<State> {
    view.map(|view| {
        State::Wifi(match (view.radio, view.link) {
            (Radio::Off | Radio::Blocked, _) => Wifi::Off,
            (Radio::On, Link::Connected) => Wifi::Connected,
            (Radio::On, Link::Connecting | Link::Disconnected) => Wifi::Disconnected,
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
