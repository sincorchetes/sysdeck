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
    },
    /// Connects to a network that does not announce its name, saving a profile for it.
    JoinHidden {
        interface: String,
        name: String,
        security: Security,
        password: Option<Secret>,
    },
    /// Deletes a saved profile.
    Forget { profile: String },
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
}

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
}

impl NetworkManager {
    pub fn new(connection: Connection) -> Self {
        Self { connection }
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
        Ok(parse::snapshot(
            &radio,
            Some(interface),
            networks,
            &profiles,
        ))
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
            } => {
                let password = password.as_ref();
                let joined = self.join(interface, access_point, *security, password);
                done(joined.await)
            }
            Command::JoinHidden {
                interface,
                name,
                security,
                password,
            } => {
                let joined = self.join_hidden(interface, name, *security, password.as_ref());
                done(joined.await)
            }
            Command::Forget { profile } => done(self.forget(profile).await),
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

mod connect;
mod edit;
mod profiles;

#[cfg(test)]
mod connect_tests;
#[cfg(test)]
mod edit_tests;
#[cfg(test)]
mod flow_tests;
#[cfg(test)]
mod tests;
