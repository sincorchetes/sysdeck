//! The conversation with `power-profiles-daemon` and UPower over the system bus.
//!
//! The daemon asks polkit itself when a profile is changed (an active local session may do
//! it without a password), so the panel talks to it directly from the unprivileged TUI.

mod command;
mod failure;
mod reading;

use std::{num::NonZeroUsize, path::PathBuf};

use futures_util::stream::{Select, select};
use rust_i18n::t;
use sysdeck_core::{
    daemon::{apply_power_profile, set_charge_mode, set_power_saving, write_logind},
    dbus::{UnitAction, ZbusSystemd},
    grant,
    logind_dropin::Dropin,
};
use zbus::{Connection, MatchRule, MessageStream, Proxy, message::Type};

pub use command::Command;
pub use failure::{Failure, describe, failure};

use crate::{
    auto,
    model::{ChargeMode, Saving, Snapshot, SystemProfile},
    parse::{self, Properties},
    profiles, session_form,
};

const PROFILES: &str = "org.freedesktop.UPower.PowerProfiles";
const PROFILES_PATH: &str = "/org/freedesktop/UPower/PowerProfiles";
const UPOWER: &str = "org.freedesktop.UPower";
const UPOWER_PATH: &str = "/org/freedesktop/UPower";
/// Signals kept for the job while it is busy, so a flood of them cannot fill memory.
const QUEUED_SIGNALS: NonZeroUsize = NonZeroUsize::new(64).unwrap();

/// Runs a blocking job (the configuration file) off the async threads.
async fn blocking(job: impl FnOnce() -> Result<(), String> + Send + 'static) -> Result<(), String> {
    tokio::task::spawn_blocking(job)
        .await
        .map_err(|e| e.to_string())?
}

/// What `sysdeck-logindd` answered, as a sentence: that it was not given its file, with the
/// command that gives it, that it is not there, or its own words.
pub(crate) fn logind_not_written(error: &zbus::Error) -> String {
    if grant::LOGIND.is_refusal(error) {
        return t!("not_granted", command = grant::LOGIND.command()).into_owned();
    }
    match failure(error) {
        Failure::Unavailable => "sysdeck-logindd is not installed".to_owned(),
        Failure::Other(reason) => reason,
    }
}

pub type Changes = Select<MessageStream, MessageStream>;

#[derive(Clone)]
pub struct Power {
    connection: Connection,
    /// Where the kernel's files are: `/sys`, or a tree laid out like it in the tests.
    sys: PathBuf,
    proc: PathBuf,
    /// A file that is there on NixOS and on nothing else: its configuration is declarative.
    declarative: PathBuf,
}

impl Power {
    pub fn new(connection: Connection) -> Self {
        Self::reading(
            connection,
            "/sys".into(),
            "/proc".into(),
            "/etc/NIXOS".into(),
        )
    }

    pub fn reading(
        connection: Connection,
        sys: PathBuf,
        proc: PathBuf,
        declarative: PathBuf,
    ) -> Self {
        Self {
            connection,
            sys,
            proc,
            declarative,
        }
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
            system: self.system().await,
            scheduler: self.scheduler().await,
        })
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

    /// What changes the icon of the bar: the profile of the daemon, and where the power comes
    /// from. The batteries of UPower (`…/devices/*`) tell their charge every few seconds, and a
    /// reading of everything is not worth that.
    pub async fn changes_of_profile(&self) -> zbus::Result<Changes> {
        let on = |path: &'static str| async move {
            let rule = MatchRule::builder()
                .msg_type(Type::Signal)
                .sender(UPOWER)
                .path(path)
                .build()?;
            MessageStream::for_match_rule(rule, &self.connection, Some(QUEUED_SIGNALS)).await
        };
        Ok(select(on(PROFILES_PATH).await?, on(UPOWER_PATH).await?))
    }

    /// Where `/sys` is read from.
    pub(crate) fn sys(&self) -> PathBuf {
        self.sys.clone()
    }

    pub(crate) fn connection(&self) -> &Connection {
        &self.connection
    }

    /// Carries out a command. The error is a sentence for the user.
    pub async fn run(&self, command: &Command) -> Result<(), String> {
        match command {
            Command::Refresh | Command::ReadSession | Command::ReadLogind => Ok(()),
            Command::WriteLogind(dropin) => self.write_logind(dropin).await,
            Command::SaveSession(chosen) => {
                let chosen = chosen.clone();
                blocking(move || session_form::save(chosen)).await
            }
            Command::Set(name) => self.set(name).await,
            Command::ApplySystem(profile) => self.apply_system(*profile, true).await,
            Command::ApplyAuto(profile) => self.apply_system(*profile, false).await,
            Command::SetAuto(on) => {
                let on = *on;
                tokio::task::spawn_blocking(move || auto::save(on))
                    .await
                    .map_err(|e| e.to_string())?
            }
            Command::SetSaving { saving, on } => self.set_saving(*saving, *on).await,
            Command::SetCharge(mode) => self.set_charge(*mode).await,
            Command::SaveProfile { replacing, profile } => {
                let (replacing, profile) = (replacing.clone(), profile.clone());
                blocking(move || profiles::save(replacing, profile)).await
            }
            Command::DeleteProfile(name) => {
                let name = name.clone();
                blocking(move || profiles::delete(name)).await
            }
            Command::Sequence(steps) => {
                for step in steps {
                    Box::pin(self.run(step)).await?;
                }
                Ok(())
            }
            Command::Scheduler { unit, action } => self.control_unit(unit, *action).await,
        }
    }

    /// Both from a key press, so polkit may ask. logind is reloaded, never restarted.
    async fn write_logind(&self, dropin: &Dropin) -> Result<(), String> {
        write_logind(&self.connection, dropin, true)
            .await
            .map_err(|e| logind_not_written(&e))?;
        self.control_unit("systemd-logind.service", UnitAction::Reload)
            .await
            .map_err(|e| t!("l_not_reloaded", error = e).into_owned())
    }

    /// Restarts or stops the unit of the scheduler through systemd, which asks polkit itself.
    /// It is a key press that asks, so polkit may ask the user to authenticate.
    async fn control_unit(&self, unit: &str, action: UnitAction) -> Result<(), String> {
        ZbusSystemd::new(self.connection.clone())
            .control(unit, action, true)
            .await
            .map_err(|e| e.to_string())
    }

    /// Asks `sysdeck-powerd` to apply the profile. A key press asks with `interactive`, so
    /// polkit may ask the user to authenticate; a change of supply does not.
    async fn apply_system(&self, profile: SystemProfile, interactive: bool) -> Result<(), String> {
        match apply_power_profile(&self.connection, profile, interactive).await {
            Ok(()) => Ok(()),
            Err(e) if failure(&e) == Failure::Unavailable => {
                Err("sysdeck-powerd is not running (services.sysdeckd.power.enable)".to_owned())
            }
            Err(e) => Err(describe(&e)),
        }
    }

    /// Asks `sysdeck-powerd` to switch a saving. It is a key press that asks, so polkit may
    /// ask the user to authenticate.
    async fn set_saving(&self, saving: Saving, on: bool) -> Result<(), String> {
        match set_power_saving(&self.connection, saving, on, true).await {
            Ok(()) => Ok(()),
            Err(e) if failure(&e) == Failure::Unavailable => {
                Err("sysdeck-powerd is not running (services.sysdeckd.power.enable)".to_owned())
            }
            Err(e) => Err(describe(&e)),
        }
    }

    /// Asks `sysdeck-powerd` how the battery is to be charged. It is a key press that asks, so
    /// polkit may ask the user to authenticate.
    async fn set_charge(&self, mode: ChargeMode) -> Result<(), String> {
        match set_charge_mode(&self.connection, mode, true).await {
            Ok(()) => Ok(()),
            Err(e) if failure(&e) == Failure::Unavailable => {
                Err("sysdeck-powerd is not running (services.sysdeckd.power.enable)".to_owned())
            }
            Err(e) => Err(describe(&e)),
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
#[cfg(test)]
mod tests;
