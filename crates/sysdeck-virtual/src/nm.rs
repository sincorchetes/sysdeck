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
    model::{Kind, Link, Snapshot, arrange},
    parse::{self, MAX_DEVICES, Properties},
};

const SERVICE: &str = "org.freedesktop.NetworkManager";
const ROOT: &str = "/org/freedesktop/NetworkManager";
const MANAGER: &str = "org.freedesktop.NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const BRIDGE: &str = "org.freedesktop.NetworkManager.Device.Bridge";
const BOND: &str = "org.freedesktop.NetworkManager.Device.Bond";
const VLAN: &str = "org.freedesktop.NetworkManager.Device.Vlan";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const IP_TUNNEL: &str = "org.freedesktop.NetworkManager.Device.IPTunnel";
const VXLAN: &str = "org.freedesktop.NetworkManager.Device.Vxlan";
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

impl NetworkManager {
    pub fn new(connection: Connection) -> Self {
        Self { connection }
    }

    /// The virtual interfaces and what they can be made of, read now.
    pub async fn snapshot(&self) -> Result<Snapshot, Failure> {
        self.read().await.map_err(|e| failure(&e))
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
            Command::CreatePppoe {
                name,
                parent,
                user,
                password,
                service,
            } => done(
                self.create_pppoe(name, parent, user, password.as_ref(), service)
                    .await,
            ),
            Command::CreateTunnel(spec) => done(self.create_tunnel(spec).await),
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

mod builders;
mod command;
mod create;
mod edit;
mod in_use;
mod profiles;
mod read;

pub use command::{Command, Reply, TunnelSpec};
pub use create::refusal_text as create_refusal;

#[cfg(test)]
mod create_tests;
#[cfg(test)]
mod edit_tests;
#[cfg(test)]
mod flow_tests;
#[cfg(test)]
mod pppoe_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tunnel_tests;
