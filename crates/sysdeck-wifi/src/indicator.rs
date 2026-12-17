//! What the Wi-Fi indicator of the bar shows and does, with the same reading of
//! NetworkManager as the panel (`nm`) and its rules: a name is cleaned and bounded, a path
//! is only sent to NetworkManager if it is one of its own. Nothing here asks for a password:
//! a secured network with no saved profile is left to the window of the panel.
//!
//! Everything blocks, on the connection to the system bus that the process shares, so it is
//! only called from a thread that can wait.

use crate::{
    model::{LinkState, Network, Security, Snapshot},
    nm::Command,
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
            keep: false,
        }),
        (None, _) => Err(Joined::NeedsSecret),
    }
}

mod bus;

pub use bus::{connect, disconnect, follow, read, scan, set_radio, status};

#[cfg(test)]
mod tests;
