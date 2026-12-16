//! What the VPN indicator of the bar shows and does, with the same reading of NetworkManager
//! as the panel (`nm`). Nothing here asks for a secret: a VPN that needs one is left to the
//! window of the panel. Everything blocks, each on a connection of its own, so it is only
//! called from a thread that can wait.

use crate::{
    model::{Snapshot, Vpn, VpnState},
    nm::Command,
};

pub use crate::model::Status;

/// The most VPNs the menu lists.
pub const MOST_VPNS: usize = 12;

/// What the user saw of a VPN, to be checked against what is there when they choose it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    profile: String,
    name: String,
    /// Whether it was up (or coming up), which is what the choice turns round.
    up: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    /// Up, or on its way up.
    pub up: bool,
    /// Coming up or going down: a choice now would only get in the way.
    pub busy: bool,
    pub pin: Pin,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub vpns: Vec<Entry>,
}

/// What came of asking to bring a VPN up or down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toggled {
    Done,
    /// The VPN is gone or is not what the user chose any more: nothing was done.
    Changed,
    Failed,
}

fn entry_of(vpn: &Vpn) -> Entry {
    let up = vpn.state.is_up();
    Entry {
        name: vpn.name.clone(),
        up,
        busy: matches!(vpn.state, VpnState::Connecting | VpnState::Disconnecting),
        pin: Pin {
            profile: vpn.profile.clone(),
            name: vpn.name.clone(),
            up,
        },
    }
}

#[cfg(feature = "testing")]
impl Entry {
    /// An entry as a test of a menu needs one.
    pub fn for_test(name: &str, up: bool, busy: bool) -> Self {
        Self {
            name: name.to_owned(),
            up,
            busy,
            pin: Pin {
                profile: format!("/profile/{name}"),
                name: name.to_owned(),
                up,
            },
        }
    }
}

/// `None` when there is no VPN saved to show.
fn view_of(snapshot: &Snapshot) -> Option<View> {
    let vpns: Vec<Entry> = snapshot.vpns.iter().take(MOST_VPNS).map(entry_of).collect();
    (!vpns.is_empty()).then_some(View { vpns })
}

/// What to ask NetworkManager so that the VPN `pin` stands for is turned round, or why not:
/// it must still be there, with the same name, and in the state the user saw, so that a
/// choice never does the opposite of what was meant.
fn plan(snapshot: &Snapshot, pin: &Pin) -> Result<Command, Toggled> {
    let vpn = snapshot
        .vpns
        .iter()
        .find(|vpn| vpn.profile == pin.profile)
        .filter(|vpn| vpn.name == pin.name && vpn.state.is_up() == pin.up)
        .ok_or(Toggled::Changed)?;
    if pin.up {
        let active = vpn.active.clone().ok_or(Toggled::Changed)?;
        Ok(Command::Disconnect { active })
    } else {
        Ok(Command::Connect {
            profile: vpn.profile.clone(),
        })
    }
}

mod bus;

pub use bus::{follow, read, status, toggle};

#[cfg(test)]
mod tests;
