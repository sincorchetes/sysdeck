//! What the panel asks of systemd. The panel only knows this trait, so the bus can be replaced
//! by a fake in the tests.

use futures_util::future::BoxFuture;
use sysdeck_core::{
    boot,
    dbus::{UnitAction, ZbusSystemd},
    security::Audit,
    unit_file::NewUnit,
    units::Enablement,
};
use tokio::sync::OnceCell;

use rust_i18n::t;

use crate::{
    check,
    files::UnitDir,
    model::{Analysis, Snapshot},
};

pub trait Systemd: Send + Sync + 'static {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, String>>;
    fn control(
        &self,
        unit: &str,
        action: UnitAction,
        user: bool,
    ) -> BoxFuture<'_, Result<(), String>>;
    fn enablement(
        &self,
        unit: &str,
        change: Enablement,
        user: bool,
    ) -> BoxFuture<'_, Result<(), String>>;
    /// Makes a unit file for the user's own manager, has it read, and, when asked, enables it and
    /// starts it. The answer says where the file is.
    fn create(&self, unit: NewUnit, start: bool) -> BoxFuture<'_, Result<String, String>>;
    /// Why the boot of a manager took what it took.
    fn analyze(&self, user: bool) -> BoxFuture<'_, Result<Analysis, String>>;
    /// How exposed each service of a manager is, the most exposed first.
    fn audit(&self, user: bool) -> BoxFuture<'_, Result<Audit, String>>;
}

/// systemd on the system bus and the user's own on the session bus. The connections are made the
/// first time they are needed.
#[derive(Default)]
pub struct Bus {
    system: OnceCell<ZbusSystemd>,
    user: OnceCell<ZbusSystemd>,
}

impl Bus {
    async fn client(&self, user: bool) -> Result<&ZbusSystemd, String> {
        let connected = if user {
            self.user.get_or_try_init(ZbusSystemd::session).await
        } else {
            self.system.get_or_try_init(ZbusSystemd::system).await
        };
        connected.map_err(|e| e.to_string())
    }

    async fn read_one(&self, user: bool) -> Result<Snapshot, String> {
        let client = self.client(user).await?;
        let mut services = client.list_services().await.map_err(|e| e.to_string())?;
        // Timers and targets are a bonus: a failure to read them leaves the services in place.
        let mut timers = client.list_timers().await.unwrap_or_default();
        let targets = client.targets().await.ok();
        services.iter_mut().for_each(|s| s.user = user);
        timers.iter_mut().for_each(|t| t.user = user);
        let (system, user_targets) = if user {
            (None, targets)
        } else {
            (targets, None)
        };
        Ok(Snapshot {
            services,
            timers,
            system,
            user: user_targets,
        })
    }
}

impl Systemd for Bus {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, String>> {
        Box::pin(async move {
            let (system, user) = (self.read_one(false).await, self.read_one(true).await);
            match (system, user) {
                (Err(reason), Err(_)) => Err(reason),
                (system, user) => {
                    let (mut all, other) = (system.unwrap_or_default(), user.unwrap_or_default());
                    all.services.extend(other.services);
                    all.timers.extend(other.timers);
                    all.user = other.user;
                    Ok(all)
                }
            }
        })
    }

    fn control(
        &self,
        unit: &str,
        action: UnitAction,
        user: bool,
    ) -> BoxFuture<'_, Result<(), String>> {
        let unit = unit.to_owned();
        Box::pin(async move {
            let client = self.client(user).await?;
            client
                .control(&unit, action, true)
                .await
                .map_err(|e| e.to_string())
        })
    }

    fn enablement(
        &self,
        unit: &str,
        change: Enablement,
        user: bool,
    ) -> BoxFuture<'_, Result<(), String>> {
        let unit = unit.to_owned();
        Box::pin(async move {
            let client = self.client(user).await?;
            client
                .set_enablement(&unit, change, true)
                .await
                .map_err(|e| e.to_string())
        })
    }

    fn create(&self, unit: NewUnit, start: bool) -> BoxFuture<'_, Result<String, String>> {
        Box::pin(async move {
            let dir = UnitDir::of_user()?;
            let client = self.client(true).await?;
            make_unit(client, &dir, unit, start).await
        })
    }

    fn analyze(&self, user: bool) -> BoxFuture<'_, Result<Analysis, String>> {
        Box::pin(async move {
            let client = self.client(user).await?;
            let (stamps, units) = client.boot_times().await.map_err(|e| e.to_string())?;
            let target = client.default_unit().await.map_err(|e| e.to_string())?;
            Ok(Analysis {
                summary: boot::summary(&stamps, user),
                blame: boot::blame(&units),
                chain: boot::critical_chain(&units, &stamps, &target),
            })
        })
    }

    fn audit(&self, user: bool) -> BoxFuture<'_, Result<Audit, String>> {
        Box::pin(async move {
            let client = self.client(user).await?;
            client
                .audit_services(std::path::Path::new("/"))
                .await
                .map_err(|e| e.to_string())
        })
    }
}

/// Makes the unit: checked, written, read by systemd, taken away again if systemd does not take
/// it, and only then enabled and started if asked. The answer says where the file is.
pub(crate) async fn make_unit(
    client: &ZbusSystemd,
    dir: &UnitDir,
    unit: NewUnit,
    start: bool,
) -> Result<String, String> {
    unit.check().map_err(|e| e.to_string())?;
    check::host(&unit, dir).map_err(|p| p.text)?;
    let name = unit.file_name();
    let path = dir.write(&name, &unit.render())?;
    if let Some(reason) = accepted(client, &name).await? {
        // The file was made a moment ago by this call, so it is this call's to take away.
        dir.remove(&name)?;
        client.reload(true).await.map_err(|e| e.to_string())?;
        return Err(t!("check_refused", file = name, reason = reason).into_owned());
    }
    if start {
        if unit.installs() {
            client
                .set_enablement(&name, Enablement::Enable, true)
                .await
                .map_err(|e| e.to_string())?;
        }
        client.start(&name, true).await.map_err(|e| e.to_string())?;
    }
    Ok(path.display().to_string())
}

/// Has systemd read the new file and say whether it took it: after a reload, why it did not.
async fn accepted(client: &ZbusSystemd, name: &str) -> Result<Option<String>, String> {
    client.reload(true).await.map_err(|e| e.to_string())?;
    client.load_problem(name).await.map_err(|e| e.to_string())
}

#[cfg(test)]
mod make_tests;
#[cfg(test)]
mod tests;
