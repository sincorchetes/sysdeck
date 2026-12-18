//! The conversation with NetworkManager over the system bus.
//!
//! NetworkManager asks polkit itself when a call needs it (connecting, deleting a profile,
//! saving one), so the panel talks to it directly from the unprivileged TUI, with no
//! service of ours. The VPN itself is up to NetworkManager and the plugin of each VPN.

use std::{collections::HashMap, num::NonZeroUsize};

use sysdeck_core::{
    netconf::{DeleteError, IpConfig},
    secrets::{self, Question},
};
use tokio::sync::mpsc;
use zbus::{
    Connection, MatchRule, MessageStream, ObjectPath, OwnedObjectPath, Proxy, fdo, message::Type,
};

use crate::{
    model::{Snapshot, VpnState, arrange},
    parse::{self, MAX_ACTIVE, MAX_PROFILES, Properties, Settings},
};

const SERVICE: &str = "org.freedesktop.NetworkManager";
const ROOT: &str = "/org/freedesktop/NetworkManager";
const MANAGER: &str = "org.freedesktop.NetworkManager";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
const SETTINGS: &str = "org.freedesktop.NetworkManager.Settings";
const VPN_CONNECTION: &str = "org.freedesktop.NetworkManager.VPN.Connection";
const PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// Every object of NetworkManager lives under here; a path outside it is never sent a call.
const OBJECTS: &str = "/org/freedesktop/NetworkManager/";
/// Signals kept for the job while it is busy, so a flood of them cannot fill memory.
const QUEUED_SIGNALS: NonZeroUsize = NonZeroUsize::new(64).unwrap();

/// The connection that is up, its state and its addresses.
type ActiveVpn = (String, VpnState, Vec<String>);

/// Why the state could not be read, in terms the user can act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// NetworkManager is not running (or not installed).
    Unavailable,
    Other(String),
}

#[derive(Clone)]
pub struct NetworkManager {
    connection: Connection,
    /// The bus of the session, where the keyring is, if the panel can reach it.
    session: Option<Connection>,
}

impl NetworkManager {
    pub fn new(connection: Connection) -> Self {
        Self {
            connection,
            session: None,
        }
    }

    /// The saved VPNs and which are up, read now.
    pub async fn snapshot(&self) -> Result<Snapshot, Failure> {
        self.read().await.map_err(|e| failure(&e))
    }

    async fn read(&self) -> zbus::Result<Snapshot> {
        let active = self.active_vpns().await?;
        let mut paths: Vec<OwnedObjectPath> = self
            .proxy(SETTINGS_PATH, SETTINGS)
            .await?
            .call("ListConnections", &())
            .await?;
        paths.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        let mut vpns = Vec::new();
        for path in paths.iter().take(MAX_PROFILES) {
            // A profile can vanish between the list and the reading of it.
            let Ok(settings) = self.settings_of(path.as_str()).await else {
                continue;
            };
            let Some(mut vpn) = parse::profile(path.as_str(), &settings) else {
                continue;
            };
            if let Some((active_path, state, addresses)) = active.get(path.as_str()) {
                vpn.active = Some(active_path.clone());
                (vpn.state, vpn.addresses) = (*state, addresses.clone());
            }
            vpns.push(vpn);
        }
        Ok(Snapshot {
            vpns: arrange(vpns),
            keyring_open: self.keyring_open().await,
        })
    }

    /// The VPN connections that exist now, by the profile each is of, with the addresses
    /// each has inside its network once it is up.
    async fn active_vpns(&self) -> zbus::Result<HashMap<String, ActiveVpn>> {
        let manager = self.all(ROOT, MANAGER).await?;
        let mut found = HashMap::new();
        for path in parse::paths(&manager, "ActiveConnections", MAX_ACTIVE) {
            if let Ok(properties) = self.all(&path, ACTIVE).await
                && let Some((profile, active, state)) = parse::active(&path, &properties)
            {
                let addresses = match state {
                    VpnState::Connected => self.vpn_addresses(&properties).await,
                    _ => vec![],
                };
                found.insert(profile, (active, state, addresses));
            }
        }
        Ok(found)
    }

    async fn settings_of(&self, path: &str) -> zbus::Result<Settings> {
        self.proxy(path, PROFILE)
            .await?
            .call("GetSettings", &())
            .await
    }

    /// Starts answering for NetworkManager when a connection needs a password: each
    /// request comes out of `questions`.
    pub async fn serve_agent(&self, questions: mpsc::Sender<Question>) -> Result<(), String> {
        secrets::serve(&self.connection, questions).await
    }

    /// Everything NetworkManager announces: connections coming up and going down, and
    /// profiles saved and deleted. What the panel follows while it is open; the bar follows
    /// `status_changes`.
    pub async fn changes(&self) -> zbus::Result<MessageStream> {
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(SERVICE)
            .build()?;
        MessageStream::for_match_rule(rule, &self.connection, Some(QUEUED_SIGNALS)).await
    }

    /// Carries out a command. The error is a sentence for the user.
    pub async fn run(&self, command: &Command) -> Result<Reply, String> {
        let done = |result: Result<(), String>| result.map(|()| Reply::Done);
        match command {
            Command::Load { profile } => self.load(profile).await.map(Reply::Loaded),
            Command::Import { path, keep } => self.import(path, *keep).await.map(Reply::Imported),
            Command::CreateWireGuard { name, config } => self
                .create_wireguard(name, config)
                .await
                .map(Reply::Imported),
            Command::LoadPlugins => Ok(Reply::Plugins(self.plugins().await)),
            Command::Create { service, name } => {
                self.create(service, name).await.map(Reply::Created)
            }
            Command::Save {
                profile,
                ip,
                reapply,
            } => done(self.save(profile, ip, *reapply).await),
            Command::LoadOptions { profile } => {
                self.load_options(profile).await.map(Reply::Options)
            }
            Command::SaveOptions {
                profile,
                options,
                reapply,
            } => done(self.save_options(profile, options, *reapply).await),
            Command::Connect { profile } => done(self.activate(profile).await),
            Command::Disconnect { active } => done(self.deactivate(active).await),
            Command::Delete { profile, uuid } => done(self.delete(profile, uuid).await),
        }
    }

    /// NetworkManager takes the request and does it in the background: whether it worked
    /// shows in the state of the connection.
    pub(crate) async fn activate(&self, profile: &str) -> Result<(), String> {
        let any = ObjectPath::try_from("/").map_err(|e| e.to_string())?;
        let call = (object(profile)?, any.clone(), any);
        self.proxy(ROOT, MANAGER)
            .await
            .map_err(|e| describe(&e))?
            .call::<_, _, OwnedObjectPath>("ActivateConnection", &call)
            .await
            .map(|_| ())
            .map_err(|e| describe(&e))
    }

    async fn deactivate(&self, active: &str) -> Result<(), String> {
        self.proxy(ROOT, MANAGER)
            .await
            .map_err(|e| describe(&e))?
            .call::<_, _, ()>("DeactivateConnection", &(object(active)?,))
            .await
            .map_err(|e| describe(&e))
    }

    /// Deletes the profile only if it is still the one the user confirmed: the path can be
    /// handed out again, so the uuid is read again right before.
    async fn delete(&self, profile: &str, uuid: &str) -> Result<(), String> {
        object(profile)?;
        sysdeck_core::netconf::delete(&self.connection, profile, uuid)
            .await
            .map_err(|error| match error {
                DeleteError::Changed => rust_i18n::t!("profile_changed").into_owned(),
                DeleteError::Bus(reason) => reason,
            })
    }

    async fn proxy(&self, path: &str, interface: &'static str) -> zbus::Result<Proxy<'_>> {
        Proxy::new(&self.connection, SERVICE, path.to_owned(), interface).await
    }

    async fn all(&self, path: &str, interface: &str) -> zbus::Result<Properties> {
        self.proxy(path, PROPERTIES)
            .await?
            .call("GetAll", &(interface,))
            .await
    }
}

/// A path NetworkManager could own: valid, and under its own tree.
fn object(path: &str) -> Result<ObjectPath<'_>, String> {
    let valid = ObjectPath::try_from(path).map_err(|e| e.to_string())?;
    if path.starts_with(OBJECTS) {
        Ok(valid)
    } else {
        Err(format!("not a NetworkManager object: {path}"))
    }
}

/// Sorts a failed reading into what the user can do about it.
pub fn failure(error: &zbus::Error) -> Failure {
    match error {
        zbus::Error::FDO(e) => match **e {
            fdo::Error::ServiceUnknown(_) | fdo::Error::NameHasNoOwner(_) => Failure::Unavailable,
            _ => Failure::Other(error.to_string()),
        },
        _ => Failure::Other(error.to_string()),
    }
}

/// The reason NetworkManager gave, or the name of its error when it gave none.
pub fn describe(error: &zbus::Error) -> String {
    match error {
        zbus::Error::MethodError(_, Some(message), _) if !message.is_empty() => message.clone(),
        zbus::Error::MethodError(name, _, _) => {
            name.rsplit('.').next().unwrap_or(name.as_str()).to_owned()
        }
        other => other.to_string(),
    }
}

mod addresses;
mod command;
mod create;
mod edit;
mod import;
mod keyring;
mod options;
mod status;

pub use command::{Command, Config, Reply};
pub use import::{Report, explain};

#[cfg(test)]
mod create_tests;
#[cfg(test)]
mod edit_tests;
#[cfg(test)]
mod flow_tests;
#[cfg(test)]
mod import_tests;
#[cfg(test)]
mod options_tests;
#[cfg(test)]
mod tests;
