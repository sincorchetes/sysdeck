//! The Bluetooth indicator: whether the adapter is on and a device is connected, read from BlueZ
//! like the Bluetooth panel reads it.

use sysdeck_bluetooth::indicator::{self, View};

use crate::{
    state::{Bluetooth, State},
    watcher::Server,
};

/// What the bar shows of the view: nothing when the machine has no adapter.
pub fn state_of(view: Option<View>) -> Option<State> {
    view.map(|view| {
        State::Bluetooth(if !view.powered {
            Bluetooth::Off
        } else if view.devices.iter().any(|device| device.connected) {
            Bluetooth::Connected
        } else {
            Bluetooth::On
        })
    })
}

fn read() -> Option<State> {
    state_of(indicator::read())
}

/// The real BlueZ.
pub const BLUEZ: Server = Server {
    read,
    follow: indicator::follow,
};

#[cfg(test)]
mod tests;
