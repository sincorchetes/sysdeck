//! The conversation with `power-profiles-daemon` and UPower over the system bus.
//!
//! The daemon asks polkit itself when a profile is changed (an active local session may do
//! it without a password), so the panel talks to it directly from the unprivileged TUI.

use std::num::NonZeroUsize;

use futures_util::stream::{Select, select};
use zbus::{Connection, MatchRule, MessageStream, OwnedObjectPath, Proxy, fdo, message::Type};

use crate::{
    model::{Snapshot, Supply},
    parse::{self, Properties},
};

const PROFILES: &str = "org.freedesktop.UPower.PowerProfiles";
const PROFILES_PATH: &str = "/org/freedesktop/UPower/PowerProfiles";
const UPOWER: &str = "org.freedesktop.UPower";
const UPOWER_PATH: &str = "/org/freedesktop/UPower";
const DEVICE: &str = "org.freedesktop.UPower.Device";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// Every device of UPower lives under here; one outside it is never read.
const DEVICES: &str = "/org/freedesktop/UPower/devices/";
/// Most devices looked at, whatever UPower lists.
const MAX_DEVICES: usize = 16;
/// Signals kept for the job while it is busy, so a flood of them cannot fill memory.
const QUEUED_SIGNALS: NonZeroUsize = NonZeroUsize::new(64).unwrap();

/// Why the state could not be read, in terms the user can act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// `power-profiles-daemon` is not running (or not installed).
    Unavailable,
    Other(String),
}

/// What the user can ask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Use this profile, by the daemon's name for it.
    Set(String),
    /// Read everything again.
    Refresh,
}

pub type Changes = Select<MessageStream, MessageStream>;

#[derive(Clone)]
pub struct Power {
    connection: Connection,
}

impl Power {
    pub fn new(connection: Connection) -> Self {
        Self { connection }
    }

    /// The profiles and where the power comes from, read now.
    pub async fn snapshot(&self) -> Result<Snapshot, Failure> {
        let daemon = self.proxy(PROFILES_PATH, PROFILES).await?;
        let active: String = daemon
            .get_property("ActiveProfile")
            .await
            .map_err(|e| failure(&e))?;
        let profiles: Vec<Properties> = daemon
            .get_property("Profiles")
            .await
            .map_err(|e| failure(&e))?;
        let degraded: String = daemon
            .get_property("PerformanceDegraded")
            .await
            .unwrap_or_default();
        let holds: Vec<Properties> = daemon
            .get_property("ActiveProfileHolds")
            .await
            .unwrap_or_default();
        Ok(Snapshot {
            profiles: parse::profiles(&profiles),
            active: crate::model::clean(&active),
            degraded: Some(crate::model::clean(&degraded)).filter(|d| !d.is_empty()),
            holds: parse::holds(&holds),
            battery_aware: daemon.get_property("BatteryAware").await.ok(),
            supply: self.supply().await,
        })
    }

    /// Where the power comes from; `None` if UPower is not there.
    async fn supply(&self) -> Option<Supply> {
        let upower = self.proxy(UPOWER_PATH, UPOWER).await.ok()?;
        let on_battery: bool = upower.get_property("OnBattery").await.ok()?;
        let lid: bool = upower.get_property("LidIsPresent").await.unwrap_or(false);
        let paths: Vec<OwnedObjectPath> = upower.call("EnumerateDevices", &()).await.ok()?;
        let mut devices = Vec::new();
        for path in paths.iter().take(MAX_DEVICES) {
            if let Some(found) = self.device(path.as_str()).await {
                devices.push(found);
            }
        }
        let batteries = parse::batteries(&devices);
        Some(Supply {
            on_battery,
            laptop: lid || !batteries.is_empty(),
            batteries,
        })
    }

    async fn device(&self, path: &str) -> Option<Properties> {
        if !path.starts_with(DEVICES) {
            return None;
        }
        let proxy = Proxy::new(&self.connection, UPOWER, path.to_owned(), PROPERTIES)
            .await
            .ok()?;
        proxy.call("GetAll", &(DEVICE,)).await.ok()
    }

    /// Everything the daemon and UPower announce: a profile changed, the power plugged in.
    pub async fn changes(&self) -> zbus::Result<Changes> {
        let one = |sender: &'static str| async move {
            let rule = MatchRule::builder()
                .msg_type(Type::Signal)
                .sender(sender)
                .build()?;
            MessageStream::for_match_rule(rule, &self.connection, Some(QUEUED_SIGNALS)).await
        };
        Ok(select(one(PROFILES).await?, one(UPOWER).await?))
    }

    /// Carries out a command. The error is a sentence for the user.
    pub async fn run(&self, command: &Command) -> Result<(), String> {
        match command {
            Command::Refresh => Ok(()),
            Command::Set(name) => self.set(name).await,
        }
    }

    async fn set(&self, name: &str) -> Result<(), String> {
        if !parse::is_profile_name(name) {
            return Err(format!("not a profile name: {name}"));
        }
        let daemon = self
            .proxy(PROFILES_PATH, PROFILES)
            .await
            .map_err(|_| "power-profiles-daemon is not running".to_owned())?;
        daemon
            .set_property("ActiveProfile", name.to_owned())
            .await
            .map_err(|e| describe(&zbus::Error::from(e)))
    }

    async fn proxy(
        &self,
        path: &'static str,
        interface: &'static str,
    ) -> Result<Proxy<'_>, Failure> {
        let service = if interface == PROFILES {
            PROFILES
        } else {
            UPOWER
        };
        Proxy::new(&self.connection, service, path, interface)
            .await
            .map_err(|e| failure(&e))
    }
}

/// Sorts a failed reading into what the user can do about it.
pub fn failure(error: &zbus::Error) -> Failure {
    match error {
        zbus::Error::FDO(e)
            if matches!(
                **e,
                fdo::Error::ServiceUnknown(_) | fdo::Error::NameHasNoOwner(_)
            ) =>
        {
            Failure::Unavailable
        }
        zbus::Error::MethodError(name, _, _)
            if matches!(
                name.as_str(),
                "org.freedesktop.DBus.Error.ServiceUnknown"
                    | "org.freedesktop.DBus.Error.NameHasNoOwner"
            ) =>
        {
            Failure::Unavailable
        }
        other => Failure::Other(other.to_string()),
    }
}

/// The reason the daemon or polkit gave, or the name of its error when it gave none.
pub fn describe(error: &zbus::Error) -> String {
    match error {
        zbus::Error::MethodError(_, Some(message), _) if !message.is_empty() => message.clone(),
        zbus::Error::MethodError(name, _, _) => {
            name.rsplit('.').next().unwrap_or(name.as_str()).to_owned()
        }
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests;
