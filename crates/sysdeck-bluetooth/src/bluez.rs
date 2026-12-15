//! The conversation with BlueZ over the system bus.

use std::{num::NonZeroUsize, time::Duration};

use rust_i18n::t;
use sysdeck_panel::Outbox;
use tokio::time::timeout;
use zbus::{Connection, MatchRule, MessageStream, ObjectPath, Proxy, fdo, message::Type};

use crate::{
    agent::{self, Agent},
    model::Snapshot,
    network::Network,
    parse,
};

const SERVICE: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
/// Every object of BlueZ lives under here; a path outside it is never sent a call.
const OBJECTS: &str = "/org/bluez/";
/// How long a pairing may take before it is given up: BlueZ has its own limit, and this
/// is the one that keeps the panel from waiting forever if it never answers.
const PAIRING_TIME: Duration = Duration::from_secs(90);
/// Signals kept for the job while it is busy, so a flood of them cannot fill memory.
const QUEUED_SIGNALS: NonZeroUsize = NonZeroUsize::new(64).unwrap();

/// What the user can ask BlueZ to do. Paths are BlueZ's own object paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Power {
        adapter: String,
        on: bool,
    },
    /// Lets other devices find this machine for a while (`DISCOVERABLE_SECONDS`), or stops it.
    Discoverable {
        adapter: String,
        on: bool,
    },
    Scan {
        adapter: String,
        on: bool,
    },
    Connect {
        device: String,
    },
    Disconnect {
        device: String,
    },
    Trust {
        device: String,
        on: bool,
    },
    /// Removes the device and what is known about it, pairing included.
    Forget {
        adapter: String,
        device: String,
    },
    /// Pairs with the device, asking the user what BlueZ needs through the agent, and
    /// trusts it once paired so that it can reconnect by itself.
    Pair {
        device: String,
    },
    CancelPairing {
        device: String,
    },
    /// Starts or stops sharing this machine's connection with devices that connect over
    /// Bluetooth.
    Share {
        adapter: String,
        on: bool,
    },
    /// Connects to the network of a phone (or leaves it). `address` and `name` are the
    /// phone's, which NetworkManager knows it by.
    UseNetwork {
        device: String,
        address: String,
        name: String,
        on: bool,
    },
}

/// Why the state could not be read, in terms the user can act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// BlueZ is not running (or not installed).
    Unavailable,
    Other(String),
}

#[derive(Clone)]
pub struct Bluez {
    connection: Connection,
}

impl Bluez {
    pub fn new(connection: Connection) -> Self {
        Self { connection }
    }

    /// The adapter and its devices, read now.
    pub async fn snapshot(&self) -> Result<Snapshot, Failure> {
        let objects = self.managed_objects().await.map_err(|e| failure(&e))?;
        let mut snapshot = parse::snapshot(&objects);
        if let Some(adapter) = snapshot.adapter.as_mut() {
            // Sharing lives in NetworkManager; without it, nothing is being shared.
            adapter.sharing = Network::new(&self.connection).sharing().await;
        }
        Ok(snapshot)
    }

    async fn managed_objects(&self) -> zbus::Result<parse::Objects> {
        let manager = self
            .proxy("/", "org.freedesktop.DBus.ObjectManager")
            .await?;
        manager.call("GetManagedObjects", &()).await
    }

    /// Everything BlueZ announces: devices appearing, going away, and any change of one.
    pub async fn changes(&self) -> zbus::Result<MessageStream> {
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(SERVICE)
            .build()?;
        MessageStream::for_match_rule(rule, &self.connection, Some(QUEUED_SIGNALS)).await
    }

    /// Carries out a command. The error is a sentence for the user.
    pub async fn run(&self, command: &Command) -> Result<(), String> {
        match command {
            Command::Power { adapter, on } => self.set(adapter, ADAPTER, "Powered", *on).await,
            Command::Discoverable { adapter, on } => self.discoverable(adapter, *on).await,
            Command::Trust { device, on } => self.set(device, DEVICE, "Trusted", *on).await,
            Command::Scan { adapter, on } => {
                let method = if *on {
                    "StartDiscovery"
                } else {
                    "StopDiscovery"
                };
                self.call(adapter, ADAPTER, method).await
            }
            Command::Connect { device } => self.call(device, DEVICE, "Connect").await,
            Command::Disconnect { device } => self.call(device, DEVICE, "Disconnect").await,
            Command::Forget { adapter, device } => self.forget(adapter, device).await,
            Command::Pair { device } => self.pair(device).await,
            Command::CancelPairing { device } => self.call(device, DEVICE, "CancelPairing").await,
            Command::Share { adapter, on } => self.share(adapter, *on).await,
            Command::UseNetwork {
                device,
                address,
                name,
                on,
            } => self.use_network(device, address, name, *on).await,
        }
    }

    /// Starts serving the agent on this connection. Nothing reaches it until BlueZ is told
    /// about it, which happens when a pairing starts.
    pub async fn serve_agent(&self, out: Outbox) -> zbus::Result<()> {
        let server = self.connection.object_server();
        server.at(agent::PATH, Agent::new(out)).await.map(|_| ())
    }

    async fn pair(&self, device: &str) -> Result<(), String> {
        self.pair_within(device, PAIRING_TIME).await
    }

    async fn pair_within(&self, device: &str, limit: Duration) -> Result<(), String> {
        object(device)?;
        self.register_agent().await?;
        let proxy = self.proxy(device, DEVICE).await.map_err(|e| describe(&e))?;
        let pairing = proxy.call::<_, _, ()>("Pair", &());
        match timeout(limit, pairing).await {
            Ok(Err(e)) if stale::is_stale_bond(&e) => {
                return Err(self.drop_stale_bond(device).await);
            }
            Ok(result) => result.map_err(|e| describe(&e))?,
            Err(_) => {
                let _ = proxy.call::<_, _, ()>("CancelPairing", &()).await;
                return Err(t!("pairing_timed_out").into_owned());
            }
        }
        // Paired is what was asked for; a device that cannot be trusted is still paired.
        let _ = self.set(device, DEVICE, "Trusted", true).await;
        Ok(())
    }

    /// Tells BlueZ about the agent, so that it asks it, and not another, to carry out the
    /// pairings this program starts. Done each time because BlueZ forgets agents when it
    /// restarts, and BlueZ saying it already knows ours is fine.
    async fn register_agent(&self) -> Result<(), String> {
        let path = ObjectPath::try_from(agent::PATH).map_err(|e| e.to_string())?;
        let manager = self
            .proxy("/org/bluez", "org.bluez.AgentManager1")
            .await
            .map_err(|e| describe(&e))?;
        let registered = manager
            .call::<_, _, ()>("RegisterAgent", &(path, agent::CAPABILITY))
            .await;
        match registered {
            Ok(()) => Ok(()),
            Err(zbus::Error::MethodError(name, ..)) if name.ends_with(".AlreadyExists") => Ok(()),
            Err(e) => Err(describe(&e)),
        }
    }

    async fn proxy(&self, path: &str, interface: &'static str) -> zbus::Result<Proxy<'_>> {
        Proxy::new(&self.connection, SERVICE, path.to_owned(), interface).await
    }

    async fn call(&self, path: &str, interface: &'static str, method: &str) -> Result<(), String> {
        object(path)?;
        let proxy = self
            .proxy(path, interface)
            .await
            .map_err(|e| describe(&e))?;
        proxy
            .call::<_, _, ()>(method, &())
            .await
            .map_err(|e| describe(&e))
    }

    async fn forget(&self, adapter: &str, device: &str) -> Result<(), String> {
        object(adapter)?;
        let device = object(device)?;
        let proxy = self
            .proxy(adapter, ADAPTER)
            .await
            .map_err(|e| describe(&e))?;
        proxy
            .call::<_, _, ()>("RemoveDevice", &(device,))
            .await
            .map_err(|e| describe(&e))
    }

    async fn set(
        &self,
        path: &str,
        interface: &'static str,
        property: &str,
        on: bool,
    ) -> Result<(), String> {
        object(path)?;
        let proxy = self
            .proxy(path, interface)
            .await
            .map_err(|e| describe(&e))?;
        proxy
            .set_property(property, on)
            .await
            .map_err(|e| describe(&zbus::Error::from(e)))
    }
}

/// A path BlueZ could own: valid, and under its own tree.
fn object(path: &str) -> Result<ObjectPath<'_>, String> {
    let valid = ObjectPath::try_from(path).map_err(|e| e.to_string())?;
    if path.starts_with(OBJECTS) {
        Ok(valid)
    } else {
        Err(format!("not a Bluetooth object: {path}"))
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

/// The reason BlueZ gave, or the name of its error when it gave none.
pub fn describe(error: &zbus::Error) -> String {
    match error {
        zbus::Error::MethodError(_, Some(message), _) if !message.is_empty() => message.clone(),
        zbus::Error::MethodError(name, _, _) => {
            name.rsplit('.').next().unwrap_or(name.as_str()).to_owned()
        }
        other => other.to_string(),
    }
}

pub mod discoverable;
mod net;
mod stale;

#[cfg(test)]
mod flow_tests;
#[cfg(test)]
mod network_flow_tests;
#[cfg(test)]
mod pairing_flow_tests;
#[cfg(test)]
mod tests;
