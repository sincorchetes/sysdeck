//! The conversation with NetworkManager over the system bus.
//!
//! NetworkManager asks polkit itself when a call needs it (scanning, switching the radio),
//! so the panel talks to it directly from the unprivileged TUI, with no service of ours.

use std::{collections::HashMap, num::NonZeroUsize};

use sysdeck_core::{
    netconf::IpConfig,
    secrets::{self, Question},
};
use tokio::sync::mpsc;
use zbus::{
    Connection, MatchRule, MessageStream, ObjectPath, OwnedObjectPath, Proxy, Variant, fdo,
    message::Type,
};

use crate::{
    model::{Interface, Network, Secret, Security, Snapshot},
    parse::{self, MAX_ACCESS_POINTS, MAX_INTERFACES, Properties},
};

const SERVICE: &str = "org.freedesktop.NetworkManager";
const ROOT: &str = "/org/freedesktop/NetworkManager";
const MANAGER: &str = "org.freedesktop.NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const ACCESS_POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// Every object of NetworkManager lives under here; a path outside it is never sent a call.
const OBJECTS: &str = "/org/freedesktop/NetworkManager/";
/// Signals kept for the job while it is busy, so a flood of them cannot fill memory.
const QUEUED_SIGNALS: NonZeroUsize = NonZeroUsize::new(64).unwrap();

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

    /// The radio, the first WiFi interface and the networks it sees, read now.
    pub async fn snapshot(&self) -> Result<Snapshot, Failure> {
        self.read().await.map_err(|e| failure(&e))
    }

    async fn read(&self) -> zbus::Result<Snapshot> {
        let radio = self.all(ROOT, MANAGER).await?;
        let Some(interface) = self.first_interface().await? else {
            return Ok(parse::snapshot(&radio, None, vec![], &HashMap::new()));
        };
        let wireless = self.all(&interface.path, WIRELESS).await?;
        let active = parse::active_access_point(&wireless);
        let paths = parse::paths(&wireless, "AccessPoints", MAX_ACCESS_POINTS);
        let networks = self.networks(&paths, &active).await;
        let profiles = self.profiles().await;
        let mut snapshot = parse::snapshot(&radio, Some(interface), networks, &profiles);
        snapshot.hotspot = self.hotspot_up(&radio).await;
        snapshot.keyring_open = self.keyring_open().await;
        Ok(snapshot)
    }

    async fn first_interface(&self) -> zbus::Result<Option<Interface>> {
        let manager = self.proxy(ROOT, MANAGER).await?;
        let mut devices: Vec<OwnedObjectPath> = manager.call("GetDevices", &()).await?;
        devices.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        for path in devices.iter().take(MAX_INTERFACES) {
            // A device can vanish between the list and the reading of it.
            let Ok(properties) = self.all(path.as_str(), DEVICE).await else {
                continue;
            };
            if let Some(interface) = parse::interface(path.as_str(), &properties) {
                return Ok(Some(interface));
            }
        }
        Ok(None)
    }

    /// The access points that can still be read; one that went away meanwhile is skipped.
    async fn networks(&self, paths: &[String], active: &str) -> Vec<Network> {
        let mut networks = Vec::new();
        for path in paths {
            if let Ok(properties) = self.all(path, ACCESS_POINT).await
                && let Some(network) = parse::network(path, &properties, active)
            {
                networks.push(network);
            }
        }
        networks
    }

    /// Starts answering for NetworkManager when a connection needs a password: each
    /// request comes out of `questions`.
    pub async fn serve_agent(&self, questions: mpsc::Sender<Question>) -> Result<(), String> {
        secrets::serve(&self.connection, questions).await
    }

    /// Everything NetworkManager announces: access points appearing and going away, and
    /// any change of one or of the interface.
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
            Command::Save {
                interface,
                profile,
                ip,
                reapply,
            } => done(self.save(interface, profile, ip, *reapply).await),
            Command::Radio { on } => done(self.radio(*on).await),
            Command::Scan { interface } => {
                let options = Some(HashMap::new());
                done(self.call(interface, WIRELESS, "RequestScan", options).await)
            }
            Command::Disconnect { interface } => {
                done(self.call(interface, DEVICE, "Disconnect", None).await)
            }
            Command::Connect { interface, profile } => {
                done(self.activate(interface, profile).await)
            }
            Command::Join {
                interface,
                access_point,
                security,
                password,
                keep,
            } => {
                let password = password.as_ref();
                let joined = self.join(interface, access_point, *security, password, *keep);
                done(joined.await)
            }
            Command::JoinHidden {
                interface,
                name,
                security,
                password,
                keep,
            } => {
                let password = password.as_ref();
                let joined = self.join_hidden(interface, name, *security, password, *keep);
                done(joined.await)
            }
            Command::JoinEnterprise {
                interface,
                target,
                security,
                login,
            } => done(
                self.join_enterprise(interface, target, *security, login)
                    .await,
            ),
            Command::LoadSettings { profile } => self
                .load_settings(profile)
                .await
                .map(|s| Reply::Behavior(Box::new(s))),
            Command::SaveSettings {
                interface,
                profile,
                settings,
                reapply,
            } => done(
                self.save_settings(interface, profile, settings, *reapply)
                    .await,
            ),
            Command::StartHotspot {
                interface,
                name,
                security,
                password,
                band,
            } => done(
                self.start_hotspot(interface, name, *security, password, *band)
                    .await,
            ),
            Command::CheckConnectivity => done(self.check_connectivity().await),
            Command::Forget { profile, uuid } => done(self.forget(profile, uuid).await),
        }
    }

    async fn radio(&self, on: bool) -> Result<(), String> {
        self.proxy(ROOT, MANAGER)
            .await
            .map_err(|e| describe(&e))?
            .set_property("WirelessEnabled", on)
            .await
            .map_err(|e| describe(&zbus::Error::from(e)))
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

    async fn call(
        &self,
        path: &str,
        interface: &'static str,
        method: &str,
        options: Option<HashMap<&str, Variant<'_>>>,
    ) -> Result<(), String> {
        object(path)?;
        let proxy = self
            .proxy(path, interface)
            .await
            .map_err(|e| describe(&e))?;
        let reply = match options {
            Some(options) => proxy.call::<_, _, ()>(method, &(options,)).await,
            None => proxy.call::<_, _, ()>(method, &()).await,
        };
        reply.map_err(|e| describe(&e))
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

mod behavior;
mod command;
mod connect;
mod edit;
mod enterprise;
mod hotspot;
mod keyring;
mod profiles;
mod security;
mod status;

pub use command::{Command, Reply};
pub use enterprise::Target;

#[cfg(test)]
mod behavior_tests;
#[cfg(test)]
mod connect_tests;
#[cfg(test)]
mod edit_tests;
#[cfg(test)]
mod enterprise_tests;
#[cfg(test)]
mod flow_tests;
#[cfg(test)]
mod hotspot_tests;
#[cfg(test)]
mod tests;
