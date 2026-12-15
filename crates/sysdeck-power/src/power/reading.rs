//! What the panel reads of the machine besides the profiles of the daemon: the scheduler of the
//! CPU, the system profiles with the savings and the way to charge (from `/sys`), and where the
//! power comes from (UPower).

use sysdeck_core::{
    battery_charge,
    dbus::UnitKind,
    power_profile::{detect, plan, sysfs},
    power_saving,
};
use zbus::{OwnedObjectPath, Proxy};

use super::{Power, UPOWER};
use crate::{
    model::{ChargeControl, Machine, Refusal, Saving, Scheduler, Supply, System, SystemProfile},
    parse::{self, Properties},
    scheduler,
};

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

impl Power {
    /// The scheduler of the CPU, and the systemd unit that runs it when there is one.
    pub(super) async fn scheduler(&self) -> Option<Scheduler> {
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
    pub(super) async fn system(&self) -> Option<System> {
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

    /// Where the power comes from; `None` if UPower is not there.
    pub(super) async fn supply(&self) -> Option<Supply> {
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
}

/// A word of the kernel's (`schedutil`, `powersave`): short, lowercase letters, digits, `_` and `-`.
fn word(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 32
        && text
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-'))
}
