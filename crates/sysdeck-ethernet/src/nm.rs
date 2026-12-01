//! The conversation with NetworkManager over the system bus.
//!
//! NetworkManager asks polkit itself when a call needs it (connecting, disconnecting), so
//! the panel talks to it directly from the unprivileged TUI, with no service of ours.

use std::{collections::HashMap, num::NonZeroUsize};

use zbus::{
    Connection, MatchRule, MessageStream, ObjectPath, OwnedObjectPath, Proxy, Variant, fdo,
    message::Type,
};

use sysdeck_core::netconf::IpConfig;

use crate::{
    model::{Link, LinkKind, Member, Snapshot, arrange},
    parse::{self, MAX_DEVICES, Properties},
};

const SERVICE: &str = "org.freedesktop.NetworkManager";
const ROOT: &str = "/org/freedesktop/NetworkManager";
const MANAGER: &str = "org.freedesktop.NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIRED: &str = "org.freedesktop.NetworkManager.Device.Wired";
const BOND: &str = "org.freedesktop.NetworkManager.Device.Bond";
const IP4_CONFIG: &str = "org.freedesktop.NetworkManager.IP4Config";
const IP6_CONFIG: &str = "org.freedesktop.NetworkManager.IP6Config";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// Every object of NetworkManager lives under here; a path outside it is never sent a call.
const OBJECTS: &str = "/org/freedesktop/NetworkManager/";
/// Signals kept for the job while it is busy, so a flood of them cannot fill memory.
const QUEUED_SIGNALS: NonZeroUsize = NonZeroUsize::new(64).unwrap();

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

    /// The wired interfaces, read now.
    pub async fn snapshot(&self) -> Result<Snapshot, Failure> {
        self.read().await.map_err(|e| failure(&e))
    }

    async fn read(&self) -> zbus::Result<Snapshot> {
        let manager = self.proxy(ROOT, MANAGER).await?;
        let devices: Vec<OwnedObjectPath> = manager.call("GetDevices", &()).await?;
        let mut found = Vec::new();
        for path in devices.iter().take(MAX_DEVICES) {
            // A device can vanish between the list and the reading of it.
            if let Ok(Some(entry)) = self.link(path.as_str()).await {
                found.push(entry);
            }
        }
        let profiles = self.profiles().await;
        Ok(Snapshot {
            links: arrange(arrange::with_saved_bonds(
                arrange::bonded(found, &profiles),
                &profiles,
            )),
        })
    }

    /// The interface at `path`, if it is a wired one or a bond, with the paths of the
    /// interfaces in it when it is a bond.
    async fn link(&self, path: &str) -> zbus::Result<Option<(Link, Vec<String>)>> {
        let device = self.all(path, DEVICE).await?;
        let Some(first) = parse::link(path, &device, &Properties::new()) else {
            return Ok(None);
        };
        let interface = match first.kind {
            LinkKind::Wired => WIRED,
            LinkKind::Bond => BOND,
        };
        let specific = self.all(path, interface).await?;
        let Some(mut link) = parse::link(path, &device, &specific) else {
            return Ok(None);
        };
        if let Some(properties) = self.ip_config(&device, "Ip4Config", IP4_CONFIG).await {
            parse::apply_ip(&mut link, &properties);
        }
        if let Some(properties) = self.ip_config(&device, "Ip6Config", IP6_CONFIG).await {
            parse::apply_ip6(&mut link, &properties);
        }
        let slaves = parse::slaves(&specific);
        Ok(Some((link, slaves)))
    }

    /// The IP configuration an interface points to, if it has one and it can be read.
    async fn ip_config(
        &self,
        device: &Properties,
        property: &str,
        interface: &str,
    ) -> Option<Properties> {
        let path = parse::ip_config_path(device, property);
        if path.is_empty() {
            return None;
        }
        self.all(&path, interface).await.ok()
    }

    /// Everything NetworkManager announces: interfaces coming and going, cables plugged
    /// and unplugged, and any change of one.
    pub async fn changes(&self) -> zbus::Result<MessageStream> {
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(SERVICE)
            .build()?;
        MessageStream::for_match_rule(rule, &self.connection, Some(QUEUED_SIGNALS)).await
    }

    /// Carries out a command. The error is a sentence for the user.
    pub async fn run(&self, command: &Command) -> Result<Reply, String> {
        match command {
            Command::Load { profile } => self.load(profile).await.map(Reply::Loaded),
            Command::CreateBond {
                name,
                mode,
                members,
            } => self
                .create_bond(name, mode, members)
                .await
                .map(|()| Reply::Done),
            Command::DeleteBond { name } => self.delete_bond(name).await.map(|()| Reply::Done),
            Command::Connect {
                interface,
                name,
                profile,
            } => {
                let profile = profile.as_deref();
                self.connect(interface, name, profile)
                    .await
                    .map(|()| Reply::Done)
            }
            Command::Save {
                interface,
                profile,
                ip,
                reapply,
            } => self
                .save(interface, profile, ip, *reapply)
                .await
                .map(|()| Reply::Done),
            Command::Disconnect { interface } => {
                self.disconnect(interface).await.map(|()| Reply::Done)
            }
        }
    }

    async fn disconnect(&self, interface: &str) -> Result<(), String> {
        object(interface)?;
        self.proxy(interface, DEVICE)
            .await
            .map_err(|e| describe(&e))?
            .call::<_, _, ()>("Disconnect", &())
            .await
            .map_err(|e| describe(&e))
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

mod arrange;
mod bond;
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
