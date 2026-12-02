//! What the panel can ask NetworkManager to do, and what comes back.

use sysdeck_core::netconf::IpConfig;

use crate::model::{Kind, Member, Secret, Tunnel};

/// What the user can ask NetworkManager to do. Paths are its own object paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Connects an interface with its saved profile. `interface` is empty for one that
    /// has no device yet, which NetworkManager makes.
    Connect { interface: String, profile: String },
    /// Takes the interface down.
    Disconnect { interface: String },
    /// Makes a bridge of these interfaces and brings it up (see `crate::make`).
    CreateBridge {
        name: String,
        stp: bool,
        members: Vec<Member>,
    },
    /// Makes a VLAN on an interface and brings it up.
    CreateVlan {
        name: String,
        parent: Member,
        id: u32,
    },
    /// Makes a PPPoE connection over an interface and brings it up. Without a password the
    /// connection logs in with the user alone.
    CreatePppoe {
        name: String,
        parent: Member,
        user: String,
        password: Option<Secret>,
        service: String,
    },
    /// Makes a tunnel and brings it up.
    CreateTunnel(TunnelSpec),
    /// Deletes a bridge (and the profiles that make interfaces members of it) or a VLAN.
    Delete { name: String, kind: Kind },
    /// Reads the IP settings of a profile, to edit them. The job answers with
    /// [`crate::job::Message::Loaded`], not with a plain result.
    Load { profile: String },
    /// Saves IP settings in the profile and, when `reapply` is set (the interface is up),
    /// connects it again so they apply now.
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
    /// The IP settings a [`Command::Load`] asked for.
    Loaded(IpConfig),
}

/// What a tunnel is asked to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TunnelSpec {
    pub tunnel: Tunnel,
    pub name: String,
    /// The interface it goes over, if it is tied to one.
    pub parent: Option<Member>,
    /// The address it starts from; empty leaves it to the route to the other end.
    pub local: String,
    /// The other end; for a VXLAN, the other end or the group it joins (or empty).
    pub remote: String,
    /// The id of a VXLAN (not used by the others).
    pub id: u32,
}
