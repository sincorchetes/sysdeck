//! The VPN indicator: whether any VPN is up, read from NetworkManager like the VPN panel
//! reads it.

use sysdeck_vpn::indicator::{self, Status};

use crate::{
    state::{State, Vpn},
    watcher::Server,
};

/// What the bar shows of the view: nothing when no VPN is saved.
pub fn state_of(status: Option<Status>) -> Option<State> {
    status.map(|status| State::Vpn(if status.up { Vpn::Up } else { Vpn::Down }))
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
