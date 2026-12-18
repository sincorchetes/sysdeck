//! What the panel can ask NetworkManager to do, and what comes back.

use sysdeck_core::{eap::Eap, netconf::IpConfig, wifi_settings::WifiSettings};

use super::Target;
use crate::model::{HotspotBand, Secret, Security};

/// What the user can ask NetworkManager to do. Paths are its own object paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Turns the WiFi radio on or off.
    Radio { on: bool },
    /// Looks for networks again.
    Scan { interface: String },
    /// Leaves the network the interface is connected to.
    Disconnect { interface: String },
    /// Connects with a profile NetworkManager already has, so no password is needed.
    Connect { interface: String, profile: String },
    /// Connects to a network that has no profile yet, saving one. `password` is `None`
    /// only for an open network.
    Join {
        interface: String,
        access_point: String,
        security: Security,
        password: Option<Secret>,
        /// The password is kept in the keyring, not in the profile.
        keep: bool,
    },
    /// Connects to a network that does not announce its name, saving a profile for it.
    JoinHidden {
        interface: String,
        name: String,
        security: Security,
        password: Option<Secret>,
        /// The password is kept in the keyring, not in the profile.
        keep: bool,
    },
    /// Connects to a network that logs in (802.1X), saving a profile with the login.
    JoinEnterprise {
        interface: String,
        target: Target,
        security: Security,
        login: Box<Eap>,
    },
    /// Reads how a saved profile behaves, to edit it. The job answers with
    /// [`crate::job::Message::Behavior`], not with a plain result.
    LoadSettings { profile: String },
    /// Saves how a profile behaves and, when `reapply` is set (the network is the one
    /// connected), connects with it again so the settings apply now.
    SaveSettings {
        interface: String,
        profile: String,
        settings: Box<WifiSettings>,
        reapply: bool,
    },
    /// Shares this machine's connection through a hotspot of its own, with this name and password.
    StartHotspot {
        interface: String,
        name: String,
        security: Security,
        password: Secret,
        band: HotspotBand,
    },
    /// Asks NetworkManager to check now whether the internet is reachable.
    CheckConnectivity,
    /// Deletes a saved profile, if it is still the one with this uuid.
    Forget { profile: String, uuid: String },
    /// Reads the IPv4 settings of a profile, to edit them. The job answers with
    /// [`crate::job::Message::Loaded`], not with a plain result.
    Load { profile: String },
    /// Saves IPv4 settings in the profile and, when `reapply` is set (the network is the
    /// one connected), connects with it again so they apply now.
    Save {
        interface: String,
        profile: String,
        ip: Box<IpConfig>,
        reapply: bool,
    },
}

/// What a command that worked has to say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// It was done; there is nothing to show.
    Done,
    /// The IPv4 settings a [`Command::Load`] asked for.
    Loaded(IpConfig),
    /// The behavior a [`Command::LoadSettings`] asked for.
    Behavior(Box<WifiSettings>),
}
