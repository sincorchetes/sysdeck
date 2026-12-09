//! The conversation with `power-profiles-daemon` and UPower over the system bus.
//!
//! The daemon asks polkit itself when a profile is changed (an active local session may do
//! it without a password), so the panel talks to it directly from the unprivileged TUI.

use std::{num::NonZeroUsize, path::PathBuf};

use futures_util::stream::{Select, select};
use rust_i18n::t;
use sysdeck_core::{
    battery_charge,
    daemon::{apply_power_profile, set_charge_mode, set_power_saving, write_logind},
    dbus::{UnitAction, UnitKind, ZbusSystemd},
    logind_dropin::Dropin,
    power_profile::{detect, plan, sysfs},
    power_saving,
    session_power::SessionPower,
    user_profile::UserProfile,
};
use zbus::{Connection, MatchRule, MessageStream, OwnedObjectPath, Proxy, fdo, message::Type};

use crate::{
    auto,
    model::{
        ChargeControl, ChargeMode, Machine, Refusal, Saving, Scheduler, Snapshot, Supply, System,
        SystemProfile,
    },
    parse::{self, Properties},
    profiles, scheduler, session_form,
};

const PROFILES: &str = "org.freedesktop.UPower.PowerProfiles";
const PROFILES_PATH: &str = "/org/freedesktop/UPower/PowerProfiles";
const UPOWER: &str = "org.freedesktop.UPower";
const UPOWER_PATH: &str = "/org/freedesktop/UPower";
const DEVICE: &str = "org.freedesktop.UPower.Device";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const SYSTEMD: &str = "org.freedesktop.systemd1";
const SYSTEMD_PATH: &str = "/org/freedesktop/systemd1";
const MANAGER: &str = "org.freedesktop.systemd1.Manager";
const UNIT: &str = "org.freedesktop.systemd1.Unit";
/// Every unit of systemd lives under here; one outside it is never asked.
const UNITS: &str = "/org/freedesktop/systemd1/unit/";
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
    /// Apply a system profile through `sysdeck-powerd`.
    ApplySystem(SystemProfile),
    /// Apply a system profile because the supply changed: it never asks for a password.
    ApplyAuto(SystemProfile),
    /// Turn automatic power management on or off, and remember it.
    SetAuto(bool),
    /// Switch a saving of the hardware on or off through `sysdeck-powerd`.
    SetSaving { saving: Saving, on: bool },
    /// Choose how the battery is charged through `sysdeck-powerd`.
    SetCharge(ChargeMode),
    /// Save a profile of the user's, replacing the one called `replacing` if there is one.
    SaveProfile {
        replacing: Option<String>,
        profile: UserProfile,
    },
    /// Forget a profile of the user's.
    DeleteProfile(String),
    /// Read what is chosen for the lid and idleness, to edit it.
    ReadSession,
    /// Remember what is chosen for the lid and idleness.
    SaveSession(SessionPower),
    /// Read what the drop-in of logind says, to edit it.
    ReadLogind,
    /// Have `sysdeck-logindd` write it, and logind read it.
    WriteLogind(Dropin),
    /// Do these one after another, stopping at the first that does not work.
    Sequence(Vec<Command>),
    /// Do something to the systemd unit that runs the scheduler of the CPU.
    Scheduler { unit: String, action: UnitAction },
}

/// Runs a blocking job (the configuration file) off the async threads.
async fn blocking(job: impl FnOnce() -> Result<(), String> + Send + 'static) -> Result<(), String> {
    tokio::task::spawn_blocking(job)
        .await
        .map_err(|e| e.to_string())?
}

impl Command {
    /// Whether it changes the list of profiles of the user's, which is then sent again.
    pub fn changes_profiles(&self) -> bool {
        matches!(
            self,
            Command::SaveProfile { .. } | Command::DeleteProfile(_)
        )
    }

    /// Whether what it does is not announced by a signal, so the state is read again after it.
    pub fn rereads(&self) -> bool {
        matches!(
            self,
            Command::Refresh
                | Command::ApplySystem(_)
                | Command::ApplyAuto(_)
                | Command::SetSaving { .. }
                | Command::SetCharge(_)
                | Command::Sequence(_)
                | Command::Scheduler { .. }
        )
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

    /// The scheduler of the CPU, and the systemd unit that runs it when there is one.
    async fn scheduler(&self) -> Option<Scheduler> {
        let (sys, proc) = (self.sys.clone(), self.proc.clone());
        let found = tokio::task::spawn_blocking(move || scheduler::read(&sys, &proc))
            .await
            .ok()??;
        let unit = match found.pid {
            Some(pid) => self.unit_of(pid).await,
            None => None,
        };
        Some(Scheduler {
            name: found.name,
            running: found.running,
            switch_all: found.switch_all,
            rejected: found.rejected,
            args: found.args,
            unit,
            declarative: self.declarative.exists(),
        })
    }

    /// The unit of a process, which systemd knows and anyone may ask. It is only taken if it
    /// is a service, scope or slice by its name.
    async fn unit_of(&self, pid: u32) -> Option<String> {
        let manager = Proxy::new(&self.connection, SYSTEMD, SYSTEMD_PATH, MANAGER)
            .await
            .ok()?;
        let path: OwnedObjectPath = manager.call("GetUnitByPID", &(pid,)).await.ok()?;
        if !path.as_str().starts_with(UNITS) {
            return None;
        }
        let unit = Proxy::new(&self.connection, SYSTEMD, path.as_str().to_owned(), UNIT)
            .await
            .ok()?;
        let name: String = unit.get_property("Id").await.ok()?;
        UnitKind::of(&name).map(|_| name)
    }

    /// The system profiles, read from `/sys` on a blocking task (a few small files).
    async fn system(&self) -> Option<System> {
        let root = self.sys.clone();
        tokio::task::spawn_blocking(move || {
            let offered = sysfs::available(&root);
            let (supply, current) = (sysfs::supply(&root), sysfs::current(&root));
            let profiles: Vec<_> = SystemProfile::ALL
                .iter()
                .map(|p| (*p, plan(*p, supply, &offered).err()))
                .collect();
            // The savings are for laptops: a desktop has no battery to stretch.
            let savings: Vec<_> = if supply.machine == Machine::Laptop {
                Saving::ALL
                    .into_iter()
                    .filter_map(|s| power_saving::state(&root, s).map(|state| (s, state)))
                    .collect()
            } else {
                vec![]
            };
            let modes = battery_charge::offered(&root);
            let charge = (!modes.is_empty()).then(|| ChargeControl {
                modes,
                active: battery_charge::active(&root),
            });
            // Nothing to change on this machine: no section for it.
            let no_profile = profiles
                .iter()
                .all(|(_, why)| *why == Some(Refusal::NothingToSet));
            if no_profile && savings.is_empty() && charge.is_none() {
                return None;
            }
            Some(System {
                machine: supply.machine,
                on_battery: supply.on_battery,
                governor: current.governor.clone().filter(|g| word(g)),
                active: detect(supply, &offered, &current),
                profiles,
                savings,
                charge,
            })
        })
        .await
        .ok()
        .flatten()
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
            .map_err(|e| match failure(&e) {
                Failure::Unavailable => "sysdeck-logindd is not installed".to_owned(),
                Failure::Other(reason) => reason,
            })?;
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

/// A word of the kernel's (`schedutil`, `powersave`): short, lowercase letters, digits, `_` and `-`.
fn word(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 32
        && text
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-'))
}
#[cfg(test)]
mod tests;
