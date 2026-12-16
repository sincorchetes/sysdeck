//! What the panel can ask NetworkManager to do, and what comes back.

use sysdeck_core::{netconf::IpConfig, vpn_options::Options, vpn_plugins::Plugin};

use super::Report;

/// What the user can ask NetworkManager to do. Paths are its own object paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Connects a saved VPN.
    Connect { profile: String },
    /// Takes down a VPN that is up, by its active connection.
    Disconnect { active: String },
    /// Deletes a saved VPN, with its keys and passwords.
    Delete { profile: String },
    /// Makes a VPN out of the file at this path (a WireGuard `.conf` or an OpenVPN `.ovpn`). The job answers with
    /// [`crate::job::Message::Imported`].
    Import { path: String },
    /// Lists the VPN plugins that are installed. The job answers with
    /// [`crate::job::Message::Plugins`].
    LoadPlugins,
    /// Saves a new, empty VPN of the plugin with this service. The job answers with
    /// [`crate::job::Message::Created`].
    Create { service: String, name: String },
    /// Reads the IP settings of a profile, to edit them. The job answers with
    /// [`crate::job::Message::Loaded`], not with a plain result.
    Load { profile: String },
    /// Saves IP settings in the profile and, when `reapply` is set (the VPN is up), connects
    /// it again so they apply now.
    Save {
        profile: String,
        ip: Box<IpConfig>,
        reapply: bool,
    },
    /// Reads the options of the plugin of a profile, to edit them. The job answers with
    /// [`crate::job::Message::Options`], not with a plain result.
    LoadOptions { profile: String },
    /// Saves the options of the plugin and, when `reapply` is set, connects the VPN again.
    SaveOptions {
        profile: String,
        options: Options,
        reapply: bool,
    },
}

/// What a command that worked has to say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// It was done; there is nothing to show.
    Done,
    /// The IP settings a [`Command::Load`] asked for.
    Loaded(Box<IpConfig>),
    /// The options a [`Command::LoadOptions`] asked for.
    Options(Options),
    /// The VPN a file made.
    Imported(Report),
    /// The plugins a [`Command::LoadPlugins`] asked for.
    Plugins(Vec<Plugin>),
    /// The VPN a [`Command::Create`] made.
    Created(Report),
}
