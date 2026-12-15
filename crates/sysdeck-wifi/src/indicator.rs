//! What the Wi-Fi indicator of the bar shows and does, with the same reading of
//! NetworkManager as the panel (`nm`) and its rules: a name is cleaned and bounded, a path
//! is only sent to NetworkManager if it is one of its own. Nothing here asks for a password:
//! a secured network with no saved profile is left to the window of the panel.
//!
//! Everything blocks, each on a connection of its own, so it is only called from a thread
//! that can wait.

use std::time::Duration;

use futures_util::{FutureExt, Stream, StreamExt};
use sysdeck_core::dbus::blocking::{block, forget, system};
use tokio::sync::mpsc;

use crate::{
    model::{LinkState, Network, Security, Snapshot},
    nm::{Command, NetworkManager},
};

/// The most networks the menu lists: the connected one and the strongest.
pub const MOST_NETWORKS: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Radio {
    On,
    Off,
    /// A switch of the machine turned it off, which no program can undo.
    Blocked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Disconnected,
    Connecting,
    Connected,
}

/// What the user saw of a network, to be checked against what is there when they choose it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    ssid: String,
    security: Security,
    profile: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Net {
    pub ssid: String,
    /// Signal quality, in percent.
    pub strength: u8,
    pub secured: bool,
    pub active: bool,
    /// NetworkManager already has a profile for it, so no password is needed.
    pub saved: bool,
    pub pin: Pin,
}

/// What the icon shows: the radio and the link, with no networks, which cost a reading each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    pub radio: Radio,
    pub link: Link,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub radio: Radio,
    pub link: Link,
    pub networks: Vec<Net>,
}

/// What came of asking to connect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Joined {
    Done,
    /// A password is needed, which the window of the panel asks for.
    NeedsSecret,
    /// The network is not there, or is not what the user chose any more: nothing was done.
    Changed,
    Failed,
}

impl Net {
    /// A network as a test of a menu needs one, with a pin that stands for it.
    #[cfg(feature = "testing")]
    pub fn for_test(ssid: &str, strength: u8, secured: bool, saved: bool, active: bool) -> Self {
        let security = if secured {
            Security::Wpa2
        } else {
            Security::Open
        };
        Self {
            ssid: ssid.to_owned(),
            strength,
            secured,
            active,
            saved,
            pin: Pin {
                ssid: ssid.to_owned(),
                security,
                profile: saved.then(|| "/profile".to_owned()),
            },
        }
    }
}

fn net_of(network: &Network) -> Net {
    Net {
        ssid: network.ssid.clone(),
        strength: network.strength,
        secured: network.security != Security::Open,
        active: network.active,
        saved: network.saved.is_some(),
        pin: Pin {
            ssid: network.ssid.clone(),
            security: network.security,
            profile: network.saved.clone(),
        },
    }
}

/// `None` when the machine has no Wi-Fi interface.
fn view_of(snapshot: &Snapshot) -> Option<View> {
    let Status { radio, link } = status_of(snapshot)?;
    Some(View {
        radio,
        link,
        networks: snapshot
            .networks
            .iter()
            .take(MOST_NETWORKS)
            .map(net_of)
            .collect(),
    })
}

/// `None` when the machine has no Wi-Fi interface.
fn status_of(snapshot: &Snapshot) -> Option<Status> {
    let interface = snapshot.interface.as_ref()?;
    let radio = match (snapshot.hardware_enabled, snapshot.enabled) {
        (false, _) => Radio::Blocked,
        (true, false) => Radio::Off,
        (true, true) => Radio::On,
    };
    let link = match interface.state {
        LinkState::Connected => Link::Connected,
        LinkState::Connecting => Link::Connecting,
        LinkState::Disconnected | LinkState::Unavailable => Link::Disconnected,
    };
    Some(Status { radio, link })
}

/// What to ask NetworkManager so that `pin` is joined, or why that cannot be done. The
/// network is looked up again in `snapshot`, and it must still be what the user saw: the same
/// security and the same profile, so a network that changed under its name is never joined.
fn plan(snapshot: &Snapshot, pin: &Pin) -> Result<Command, Joined> {
    let interface = snapshot.interface.as_ref().ok_or(Joined::Changed)?;
    let network = snapshot
        .networks
        .iter()
        .find(|network| network.ssid == pin.ssid)
        .filter(|network| network.security == pin.security && network.saved == pin.profile)
        .ok_or(Joined::Changed)?;
    let interface = interface.path.clone();
    match (&network.saved, network.security) {
        (Some(profile), _) => Ok(Command::Connect {
            interface,
            profile: profile.clone(),
        }),
        (None, Security::Open) => Ok(Command::Join {
            interface,
            access_point: network.path.clone(),
            security: Security::Open,
            password: None,
        }),
        (None, _) => Err(Joined::NeedsSecret),
    }
}

async fn manager() -> Option<NetworkManager> {
    system().await.map(NetworkManager::new)
}

async fn snapshot() -> Option<Snapshot> {
    let snapshot = manager().await?.snapshot().await.ok();
    if snapshot.is_none() {
        forget();
    }
    snapshot
}

/// The radio and the interface, read without the networks and their profiles.
async fn status_snapshot() -> Option<Snapshot> {
    let snapshot = manager().await?.status().await.ok();
    if snapshot.is_none() {
        forget();
    }
    snapshot
}

async fn interface_path() -> Option<String> {
    Some(status_snapshot().await?.interface?.path)
}

/// The radio, the link and the networks in range now: what the menu shows when it is opened.
pub fn read() -> Option<View> {
    block(async { view_of(&snapshot().await?) }).flatten()
}

/// The radio and the link now, which is all the icon shows: a few calls, whatever the number
/// of networks in range.
pub fn status() -> Option<Status> {
    block(async { status_of(&status_snapshot().await?) }).flatten()
}

/// How long a change waits for the ones that follow it, so a burst is read once.
const SETTLE: Duration = Duration::from_millis(500);

/// Sends `()` when the radio or the link may have changed, at most once for each [`SETTLE`],
/// until the receiver is gone or the connection is lost.
pub fn follow(events: &mpsc::Sender<()>) {
    block(async {
        let changes = manager().await?.status_changes().await.ok()?;
        settle(Box::pin(changes), events).await;
        Some(())
    });
}

/// Tells `events` of `changes`, once for each burst of them.
async fn settle<T>(mut changes: impl Stream<Item = T> + Unpin, events: &mpsc::Sender<()>) {
    while !events.is_closed() && changes.next().await.is_some() {
        tokio::time::sleep(SETTLE).await;
        while changes.next().now_or_never().flatten().is_some() {}
        // A full queue already has a reading coming.
        let _ = events.try_send(());
    }
}

async fn run(command: &Command) -> bool {
    match manager().await {
        Some(manager) => manager.run(command).await.is_ok(),
        None => false,
    }
}

/// Turns the radio on or off.
pub fn set_radio(on: bool) -> bool {
    block(run(&Command::Radio { on })).unwrap_or(false)
}

/// Looks for networks again.
pub fn scan() -> bool {
    block(async {
        let interface = interface_path().await?;
        Some(run(&Command::Scan { interface }).await)
    })
    .flatten()
    .unwrap_or(false)
}

/// Leaves the network the interface is on.
pub fn disconnect() -> bool {
    block(async {
        let interface = interface_path().await?;
        Some(run(&Command::Disconnect { interface }).await)
    })
    .flatten()
    .unwrap_or(false)
}

/// Joins the network `pin` stands for, if it is still what the user saw.
pub fn connect(pin: &Pin) -> Joined {
    block(async {
        let Some(now) = snapshot().await else {
            return Joined::Failed;
        };
        match plan(&now, pin) {
            Ok(command) if run(&command).await => Joined::Done,
            Ok(_) => Joined::Failed,
            Err(why) => why,
        }
    })
    .unwrap_or(Joined::Failed)
}

#[cfg(test)]
mod tests;
