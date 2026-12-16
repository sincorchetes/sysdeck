//! What the Ethernet indicator of the bar shows and does, with the same reading of
//! NetworkManager as the panel (`nm`). Everything blocks, on the connection to the system bus
//! that the process shares, so it is only called from a thread that can wait.

use crate::{
    model::{Link, LinkKind, LinkState, Snapshot},
    nm::Command,
};

/// The most wired interfaces the menu lists.
pub const MOST_WIRES: usize = 8;

/// What the user saw of a wired interface, to be checked against what is there when they
/// choose it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    path: String,
    name: String,
    profile: Option<String>,
    /// Whether it was connected, which is what the choice turns round.
    connected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wire {
    pub name: String,
    pub connected: bool,
    /// Whether a cable is plugged in.
    pub carrier: bool,
    /// Its first IPv4 address with the prefix, while it has one.
    pub address: Option<String>,
    pub pin: Pin,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub wires: Vec<Wire>,
}

/// What came of asking to connect or disconnect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toggled {
    Done,
    /// The interface is gone or is not what the user chose any more: nothing was done.
    Changed,
    Failed,
}

fn is_wire(link: &Link) -> bool {
    matches!(link.kind, LinkKind::Wired | LinkKind::Bond)
        && link.state != LinkState::Unavailable
        && !link.path.is_empty()
}

fn wire_of(link: &Link) -> Wire {
    let connected = link.state == LinkState::Connected;
    Wire {
        name: link.name.clone(),
        connected,
        carrier: link.carrier,
        address: link.addresses.first().cloned(),
        pin: Pin {
            path: link.path.clone(),
            name: link.name.clone(),
            profile: link.profile.clone(),
            connected,
        },
    }
}

#[cfg(feature = "testing")]
impl Wire {
    /// A wire as a test of a menu needs one.
    pub fn for_test(name: &str, connected: bool, carrier: bool, address: Option<&str>) -> Self {
        Self {
            name: name.to_owned(),
            connected,
            carrier,
            address: address.map(str::to_owned),
            pin: Pin {
                path: format!("/org/freedesktop/NetworkManager/Devices/{name}"),
                name: name.to_owned(),
                profile: None,
                connected,
            },
        }
    }
}

/// `None` when the machine has no wired interface to show.
fn view_of(snapshot: &Snapshot) -> Option<View> {
    let wires: Vec<Wire> = snapshot
        .links
        .iter()
        .filter(|link| is_wire(link))
        .take(MOST_WIRES)
        .map(wire_of)
        .collect();
    (!wires.is_empty()).then_some(View { wires })
}

/// What to ask NetworkManager so that the interface `pin` stands for is turned round, or why
/// not: it must still be there, with the same name and profile, and in the state the user
/// saw, so that a choice never does the opposite of what was meant.
fn plan(snapshot: &Snapshot, pin: &Pin) -> Result<Command, Toggled> {
    let link = snapshot
        .links
        .iter()
        .find(|link| link.path == pin.path)
        .filter(|link| link.name == pin.name && link.profile == pin.profile)
        .filter(|link| (link.state == LinkState::Connected) == pin.connected)
        .ok_or(Toggled::Changed)?;
    Ok(if pin.connected {
        Command::Disconnect {
            interface: link.path.clone(),
        }
    } else {
        Command::Connect {
            interface: link.path.clone(),
            name: link.name.clone(),
            profile: link.profile.clone(),
        }
    })
}

/// What the icon shows: whether a wired interface is connected, with no addresses and no
/// profiles, which cost a reading each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    pub connected: bool,
}

/// `None` when the machine has no wired interface to show.
fn status_of(snapshot: &Snapshot) -> Option<Status> {
    let mut wires = snapshot
        .links
        .iter()
        .filter(|link| is_wire(link))
        .peekable();
    wires.peek()?;
    Some(Status {
        connected: wires.any(|link| link.state == LinkState::Connected),
    })
}

mod bus;

pub use bus::{follow, read, status, toggle};

#[cfg(test)]
mod tests;
