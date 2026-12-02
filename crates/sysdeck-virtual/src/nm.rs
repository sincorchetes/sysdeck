//! The conversation with NetworkManager over the system bus.
//!
//! NetworkManager asks polkit itself when a call needs it (connecting, saving a profile),
//! so the panel talks to it directly from the unprivileged TUI, with no service of ours.

use std::{
    collections::{HashMap, HashSet},
    num::NonZeroUsize,
};

use zbus::{
    Connection, MatchRule, MessageStream, ObjectPath, OwnedObjectPath, Proxy, Variant, fdo,
    message::Type,
};

use crate::{
    model::{Base, Kind, Link, Snapshot, arrange},
    parse::{self, MAX_DEVICES, Properties},
};

const SERVICE: &str = "org.freedesktop.NetworkManager";
const ROOT: &str = "/org/freedesktop/NetworkManager";
const MANAGER: &str = "org.freedesktop.NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const BRIDGE: &str = "org.freedesktop.NetworkManager.Device.Bridge";
const BOND: &str = "org.freedesktop.NetworkManager.Device.Bond";
const VLAN: &str = "org.freedesktop.NetworkManager.Device.Vlan";
const IP4_CONFIG: &str = "org.freedesktop.NetworkManager.IP4Config";
const IP6_CONFIG: &str = "org.freedesktop.NetworkManager.IP6Config";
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
}

/// A virtual interface read, with the paths of what it is made of.
struct Read {
    link: Link,
    members: Vec<String>,
    parent: String,
}

impl NetworkManager {
    pub fn new(connection: Connection) -> Self {
        Self { connection }
    }

    /// The virtual interfaces and what they can be made of, read now.
    pub async fn snapshot(&self) -> Result<Snapshot, Failure> {
        self.read().await.map_err(|e| failure(&e))
    }

    async fn read(&self) -> zbus::Result<Snapshot> {
        let manager = self.proxy(ROOT, MANAGER).await?;
        let devices: Vec<OwnedObjectPath> = manager.call("GetDevices", &()).await?;
        let (mut reads, mut candidates, mut in_use) = (Vec::new(), Vec::new(), HashSet::new());
        for path in devices.iter().take(MAX_DEVICES) {
            // A device can vanish between the list and the reading of it.
            let Ok(device) = self.all(path.as_str(), DEVICE).await else {
                continue;
            };
            if let Some(candidate) = parse::candidate(path.as_str(), &device) {
                if candidate.base != Base::Wired
                    && let Ok(own) = self.all(path.as_str(), interface_of(candidate.base)).await
                {
                    in_use.extend(parse::slaves(&own));
                }
                candidates.push(candidate);
            }
            if let Ok(Some(read)) = self.virtual_link(path.as_str(), &device).await {
                reads.push(read);
            }
        }
        for candidate in &mut candidates {
            candidate.taken = in_use.contains(&candidate.member.path);
        }
        let names: HashMap<&str, &str> = candidates
            .iter()
            .map(|c| (c.member.path.as_str(), c.member.name.as_str()))
            .collect();
        let live: Vec<Link> = reads
            .into_iter()
            .map(|read| resolve(read, &names))
            .collect();
        let saved = self.saved().await;
        Ok(Snapshot {
            links: arrange(saved.attach(live)),
            candidates,
        })
    }

    /// The bridge or VLAN at `path`, if it is one, with the paths of what it is made of.
    async fn virtual_link(&self, path: &str, device: &Properties) -> zbus::Result<Option<Read>> {
        let Some(kind) = parse::kind(device) else {
            return Ok(None);
        };
        let specific = self
            .all(path, if kind == Kind::Bridge { BRIDGE } else { VLAN })
            .await?;
        let Some(mut link) = parse::link(path, device, &specific) else {
            return Ok(None);
        };
        if let Some(config) = self.ip_config(device, "Ip4Config", IP4_CONFIG).await {
            let found = sysdeck_core::ip_state::ipv4(&config, crate::model::MAX_ADDRESSES);
            (link.addresses, link.gateway, link.dns) = (found.addresses, found.gateway, found.dns);
        }
        if let Some(config) = self.ip_config(device, "Ip6Config", IP6_CONFIG).await {
            let found = sysdeck_core::ip_state::ipv6(&config, crate::model::MAX_ADDRESSES);
            (link.addresses6, link.gateway6, link.dns6) =
                (found.addresses, found.gateway, found.dns);
        }
        Ok(Some(Read {
            members: parse::slaves(&specific),
            parent: parse::path(&specific, "Parent"),
            link,
        }))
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

    /// Everything NetworkManager announces: interfaces coming and going, and any change
    /// of one.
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
            Command::CreateBridge { name, stp, members } => {
                done(self.create_bridge(name, *stp, members).await)
            }
            Command::CreateVlan { name, parent, id } => {
                done(self.create_vlan(name, parent, *id).await)
            }
            Command::Delete { name, kind } => done(self.delete(name, *kind).await),
            Command::Connect { interface, profile } => {
                done(self.activate(profile, interface).await)
            }
            Command::Disconnect { interface } => done(self.disconnect(interface).await),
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

    /// Activates a profile on a device (`""` lets NetworkManager make it). NetworkManager
    /// takes the request and does it in the background: whether it worked shows in the
    /// state of the interface.
    pub(super) async fn activate(&self, profile: &str, device: &str) -> Result<(), String> {
        let device = if device.is_empty() {
            ObjectPath::try_from("/").map_err(|e| e.to_string())?
        } else {
            object(device)?
        };
        let any = ObjectPath::try_from("/").map_err(|e| e.to_string())?;
        self.proxy(ROOT, MANAGER)
            .await
            .map_err(|e| describe(&e))?
            .call::<_, _, OwnedObjectPath>("ActivateConnection", &(object(profile)?, device, any))
            .await
            .map(|_| ())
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

/// Which interface of a device lists its members.
fn interface_of(base: Base) -> &'static str {
    match base {
        Base::Bridge => BRIDGE,
        _ => BOND,
    }
}

/// The names of what a virtual interface is made of, from their paths.
fn resolve(read: Read, names: &HashMap<&str, &str>) -> Link {
    let mut link = read.link;
    link.members = read
        .members
        .iter()
        .filter_map(|path| names.get(path.as_str()).map(|name| (*name).to_owned()))
        .collect();
    link.parent = names
        .get(read.parent.as_str())
        .map(|name| (*name).to_owned());
    link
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

mod command;
mod create;
mod edit;
mod profiles;

pub use command::{Command, Reply};
pub use create::refusal_text as create_refusal;

#[cfg(test)]
mod create_tests;
#[cfg(test)]
mod edit_tests;
#[cfg(test)]
mod flow_tests;
#[cfg(test)]
mod tests;
