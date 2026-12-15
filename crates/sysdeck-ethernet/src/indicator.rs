//! What the Ethernet indicator of the bar shows and does, with the same reading of
//! NetworkManager as the panel (`nm`). Everything blocks, each on a connection of its own, so
//! it is only called from a thread that can wait.

use std::future::Future;

use futures_util::StreamExt;
use tokio::sync::mpsc;
use zbus::Connection;

use crate::{
    model::{Link, LinkKind, LinkState, Snapshot},
    nm::{Command, NetworkManager},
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

fn block<T>(work: impl Future<Output = T>) -> Option<T> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;
    Some(runtime.block_on(work))
}

async fn manager() -> Option<NetworkManager> {
    Connection::system().await.ok().map(NetworkManager::new)
}

async fn snapshot() -> Option<Snapshot> {
    manager().await?.snapshot().await.ok()
}

/// The wired interfaces now.
pub fn read() -> Option<View> {
    block(async { view_of(&snapshot().await?) }).flatten()
}

/// Sends `()` for each thing NetworkManager announces, until the receiver is gone or the
/// connection is lost.
pub fn follow(events: &mpsc::Sender<()>) {
    block(async {
        let mut changes = manager().await?.changes().await.ok()?;
        while !events.is_closed() && changes.next().await.is_some() {
            // A full queue already has a reading coming.
            let _ = events.try_send(());
        }
        Some(())
    });
}

/// Connects the interface `pin` stands for, or takes it down if it was connected, if it is
/// still what the user saw.
pub fn toggle(pin: &Pin) -> Toggled {
    block(async {
        let Some(manager) = manager().await else {
            return Toggled::Failed;
        };
        let Ok(now) = manager.snapshot().await else {
            return Toggled::Failed;
        };
        match plan(&now, pin) {
            Ok(command) if manager.run(&command).await.is_ok() => Toggled::Done,
            Ok(_) => Toggled::Failed,
            Err(why) => why,
        }
    })
    .unwrap_or(Toggled::Failed)
}

#[cfg(test)]
mod tests;
