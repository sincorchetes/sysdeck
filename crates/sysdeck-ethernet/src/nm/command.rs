//! What the panel can ask NetworkManager to do, and what comes back.

use sysdeck_core::{eap::Eap, netconf::IpConfig, wired_settings::WiredSettings};

use crate::model::Member;

/// What the user can ask NetworkManager to do. Paths are its own object paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Connects the interface with its saved profile, or with a new one (the default,
    /// asking the network for an address) that NetworkManager saves.
    Connect {
        interface: String,
        name: String,
        profile: Option<String>,
    },
    /// Takes the interface down.
    Disconnect { interface: String },
    /// Reads the IPv4 settings of a profile, to edit them. The job answers with
    /// [`crate::job::Message::Loaded`], not with a plain result.
    Load { profile: String },
    /// Makes a bond with these interfaces and brings it up (see `crate::bond`).
    CreateBond {
        name: String,
        mode: String,
        members: Vec<Member>,
    },
    /// Reads how a saved profile behaves, to edit it. The job answers with
    /// [`crate::job::Message::Behavior`], not with a plain result.
    LoadSettings { profile: String },
    /// Saves how a profile behaves and, when `reapply` is set (the interface is connected
    /// with it), connects the interface again so it applies now.
    SaveSettings {
        interface: String,
        profile: String,
        settings: Box<WiredSettings>,
        reapply: bool,
    },
    /// Makes the saved profile log in (802.1X) with this login and, when `reapply` is set
    /// (the interface is connected with it), connects the interface again.
    SaveLogin {
        interface: String,
        profile: String,
        login: Box<Eap>,
        reapply: bool,
    },
    /// Deletes a bond and the profiles that make interfaces members of it.
    DeleteBond { name: String },
    /// Saves IPv4 settings in the profile and, when `reapply` is set (the interface is
    /// connected with it), connects the interface again so they apply now.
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
    Behavior(Box<WiredSettings>),
}
