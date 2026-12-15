//! What the VPN indicator of the bar shows and does, with the same reading of NetworkManager
//! as the panel (`nm`). Nothing here asks for a secret: a VPN that needs one is left to the
//! window of the panel. Everything blocks, each on a connection of its own, so it is only
//! called from a thread that can wait.

use std::future::Future;

use futures_util::StreamExt;
use tokio::sync::mpsc;
use zbus::Connection;

use crate::{
    model::{Snapshot, Vpn, VpnState},
    nm::{Command, NetworkManager},
};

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

fn is_up(state: VpnState) -> bool {
    matches!(state, VpnState::Connected | VpnState::Connecting)
}

fn entry_of(vpn: &Vpn) -> Entry {
    let up = is_up(vpn.state);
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
        .filter(|vpn| vpn.name == pin.name && is_up(vpn.state) == pin.up)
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

/// The saved VPNs and which are up, now.
pub fn read() -> Option<View> {
    block(async { view_of(&manager().await?.snapshot().await.ok()?) }).flatten()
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

/// Brings the VPN `pin` stands for up, or down if it was up, if it is still what the user saw.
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
