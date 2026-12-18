//! What the panel can ask NetworkManager to do, and what comes back.

use sysdeck_core::{netconf::IpConfig, vpn_options::Options, vpn_plugins::Plugin};

use super::Report;

/// The text of a WireGuard configuration filled in by hand. It holds keys, so it is never
/// printed: not even by a `{:?}` of the command that carries it.
#[derive(Clone, PartialEq, Eq)]
pub struct Config(pub String);

impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Config(..)")
    }
}

/// What the user can ask NetworkManager to do. Paths are its own object paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Connects a saved VPN.
    Connect { profile: String },
    /// Takes down a VPN that is up, by its active connection.
    Disconnect { active: String },
    /// Deletes a saved VPN, with its keys and passwords, if it is still the one with this uuid.
    Delete { profile: String, uuid: String },
    /// Makes a VPN out of the file at this path (a WireGuard `.conf` or an OpenVPN `.ovpn`). The job answers with
    /// [`crate::job::Message::Imported`].
    Import {
        path: String,
        /// The password of the VPN, if it has one, is left to the keyring.
        keep: bool,
    },
    /// Makes a WireGuard VPN named `name` out of what the user filled in, read as a `.conf`.
    /// The job answers with [`crate::job::Message::Imported`].
    CreateWireGuard { name: String, config: Config },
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
