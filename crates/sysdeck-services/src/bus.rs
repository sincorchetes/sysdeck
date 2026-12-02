//! What the panel asks of systemd. The panel only knows this trait, so the bus can be replaced
//! by a fake in the tests.

use futures_util::future::BoxFuture;
use sysdeck_core::{
    dbus::{UnitAction, ZbusSystemd},
    unit_file::NewUnit,
    units::Enablement,
};
use tokio::sync::OnceCell;

use crate::{files::UnitDir, model::Snapshot};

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
            unit.check().map_err(|e| e.to_string())?;
            let name = unit.file_name();
            let path = UnitDir::of_user()?.write(&name, &unit.render())?;
            let client = self.client(true).await?;
            client.reload(true).await.map_err(|e| e.to_string())?;
            if start {
                client
                    .set_enablement(&name, Enablement::Enable, true)
                    .await
                    .map_err(|e| e.to_string())?;
                client.start(&name, true).await.map_err(|e| e.to_string())?;
            }
            Ok(path.display().to_string())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On a machine with systemd the real services are read; elsewhere there is nothing to check.
    #[tokio::test]
    async fn the_real_systemd_is_read_when_there_is_one() {
        if !std::path::Path::new("/run/systemd/system").exists() {
            return;
        }
        let snapshot = Bus::default().read().await.expect("systemd answers");
        assert!(
            snapshot
                .services
                .iter()
                .any(|s| s.name.ends_with(".service") && !s.user)
        );
        assert!(snapshot.timers.iter().all(|t| t.name.ends_with(".timer")));
        assert!(snapshot.system.is_some_and(|t| !t.default.is_empty()));
    }
}
