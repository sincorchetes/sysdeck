//! The conversation with NetworkManager and ModemManager over the system bus.
//!
//! NetworkManager asks polkit itself when a call needs it (connecting, saving a profile),
//! and so does ModemManager (the PIN of a SIM), so the panel talks to them directly from
//! the unprivileged TUI, with no service of ours.

use std::num::NonZeroUsize;

use futures_util::stream::{self, Select};
use zbus::{
    Connection, MatchRule, MessageStream, ObjectPath, OwnedObjectPath, Proxy, fdo, message::Type,
};

use crate::{
    model::{Lock, Modem, Snapshot, Technology, arrange},
    parse::{self, Properties},
};

const NM: &str = "org.freedesktop.NetworkManager";
const ROOT: &str = "/org/freedesktop/NetworkManager";
const MANAGER: &str = "org.freedesktop.NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const IP4_CONFIG: &str = "org.freedesktop.NetworkManager.IP4Config";
const MM: &str = "org.freedesktop.ModemManager1";
const MM_MODEM: &str = "org.freedesktop.ModemManager1.Modem";
const MM_3GPP: &str = "org.freedesktop.ModemManager1.Modem.Modem3gpp";
const MM_SIM: &str = "org.freedesktop.ModemManager1.Sim";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// Every object of NetworkManager lives under here; a path outside it is never sent a call.
const OBJECTS: &str = "/org/freedesktop/NetworkManager/";
/// Most devices looked at: each one is a call.
const MAX_DEVICES: usize = 64;
/// Signals kept for the job while it is busy, so a flood of them cannot fill memory.
const QUEUED_SIGNALS: NonZeroUsize = NonZeroUsize::new(64).unwrap();

/// Everything NetworkManager and ModemManager announce.
pub type Changes = Select<MessageStream, MessageStream>;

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

    /// The modems and the profiles, read now.
    pub async fn snapshot(&self) -> Result<Snapshot, Failure> {
        self.read().await.map_err(|e| failure(&e))
    }

    async fn read(&self) -> zbus::Result<Snapshot> {
        let manager = self.proxy(NM, ROOT, MANAGER).await?;
        let devices: Vec<OwnedObjectPath> = manager.call("GetDevices", &()).await?;
        let mut modems = Vec::new();
        for path in devices.iter().take(MAX_DEVICES) {
            // A device can vanish between the list and the reading of it.
            if let Ok(Some(modem)) = self.modem(path.as_str()).await {
                modems.push(modem);
            }
        }
        Ok(arrange(modems, self.profiles().await))
    }

    /// The device at `path`, if it is a modem, with what ModemManager says of it.
    async fn modem(&self, path: &str) -> zbus::Result<Option<Modem>> {
        let device = self.all(NM, path, DEVICE).await?;
        let Some(found) = parse::device(&device) else {
            return Ok(None);
        };
        let info = self.modem_info(&found.udi).await;
        let mut modem = Modem {
            path: path.to_owned(),
            name: if info.name.is_empty() {
                found.interface.clone()
            } else {
                info.name
            },
            state: found.state,
            operator: info.operator,
            technology: info.technology.unwrap_or(Technology::Unknown),
            signal: info.signal,
            lock: info.lock.unwrap_or(Lock::Unknown),
            sim: info.sim,
            addresses: vec![],
        };
        let config = parse::ip_config_path(&device, "Ip4Config");
        if !config.is_empty()
            && let Ok(properties) = self.all(NM, &config, IP4_CONFIG).await
        {
            modem.addresses =
                sysdeck_core::ip_state::ipv4(&properties, crate::model::MAX_ADDRESSES).addresses;
        }
        Ok(Some(modem))
    }

    /// What ModemManager says of the modem at `udi`. Without it (it is not running, or does
    /// not have this modem) there is nothing but what NetworkManager knows.
    async fn modem_info(&self, udi: &str) -> parse::Info {
        if !udi.starts_with(parse::MODEM_PATH) || ObjectPath::try_from(udi).is_err() {
            return parse::Info::default();
        }
        let Ok(modem) = self.all(MM, udi, MM_MODEM).await else {
            return parse::Info::default();
        };
        let threegpp = self.all(MM, udi, MM_3GPP).await.unwrap_or_default();
        parse::info(&modem, &threegpp)
    }

    /// Everything NetworkManager and ModemManager announce: modems coming and going, and any
    /// change of one (the signal, the operator, the state).
    pub async fn changes(&self) -> zbus::Result<Changes> {
        let from = |sender: &'static str| {
            MatchRule::builder()
                .msg_type(Type::Signal)
                .sender(sender)
                .build()
        };
        let nm = MessageStream::for_match_rule(from(NM)?, &self.connection, Some(QUEUED_SIGNALS));
        let mm = MessageStream::for_match_rule(from(MM)?, &self.connection, Some(QUEUED_SIGNALS));
        Ok(stream::select(nm.await?, mm.await?))
    }

    /// Carries out a command. The error is a sentence for the user.
    pub async fn run(&self, command: &Command) -> Result<Reply, String> {
        let done = |result: Result<(), String>| result.map(|()| Reply::Done);
        match command {
            Command::Load { path } => self
                .load_profile(path)
                .await
                .map(|profile| Reply::Loaded(Box::new(profile))),
            Command::Create { profile } => done(self.create_profile(profile).await),
            Command::Save { path, profile } => done(self.save_profile(path, profile).await),
            Command::Delete { path, uuid } => done(self.delete_profile(path, uuid).await),
            Command::Connect { device, profile } => done(self.activate(profile, device).await),
            Command::Disconnect { device } => done(self.disconnect(device).await),
            Command::Unlock { sim, pin } => done(self.unlock(sim, pin.expose()).await),
        }
    }

    async fn disconnect(&self, device: &str) -> Result<(), String> {
        object(device)?;
        self.proxy(NM, device, DEVICE)
            .await
            .map_err(|e| describe(&e))?
            .call::<_, _, ()>("Disconnect", &())
            .await
            .map_err(|e| describe(&e))
    }

    /// NetworkManager takes the request and does it in the background: whether it worked
    /// shows in the state of the modem.
    async fn activate(&self, profile: &str, device: &str) -> Result<(), String> {
        let any = ObjectPath::try_from("/").map_err(|e| e.to_string())?;
        self.proxy(NM, ROOT, MANAGER)
            .await
            .map_err(|e| describe(&e))?
            .call::<_, _, OwnedObjectPath>(
                "ActivateConnection",
                &(object(profile)?, object(device)?, any),
            )
            .await
            .map(|_| ())
            .map_err(|e| describe(&e))
    }

    /// Sends the PIN to the SIM at `sim`. The PIN is checked first and goes nowhere else.
    async fn unlock(&self, sim: &str, pin: &str) -> Result<(), String> {
        if !sim.starts_with(parse::SIM_PATH) {
            return Err(format!("not a SIM: {sim}"));
        }
        if !sysdeck_core::gsm_profile::is_pin(pin) {
            return Err(rust_i18n::t!("profile_bad_pin").into_owned());
        }
        self.proxy(MM, sim, MM_SIM)
            .await
            .map_err(|e| describe(&e))?
            .call::<_, _, ()>("SendPin", &(pin,))
            .await
            .map_err(|e| describe(&e))
    }

    async fn proxy(
        &self,
        service: &'static str,
        path: &str,
        interface: &'static str,
    ) -> zbus::Result<Proxy<'_>> {
        Proxy::new(&self.connection, service, path.to_owned(), interface).await
    }

    async fn all(
        &self,
        service: &'static str,
        path: &str,
        interface: &str,
    ) -> zbus::Result<Properties> {
        self.proxy(service, path, PROPERTIES)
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

mod command;
mod profiles;

pub use command::{Command, Reply};

#[cfg(test)]
mod flow_tests;
#[cfg(test)]
mod profile_tests;
#[cfg(test)]
mod tests;
