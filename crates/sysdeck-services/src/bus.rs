//! What the panel asks of systemd. The panel only knows this trait, so the bus can be replaced
//! by a fake in the tests.

use futures_util::future::BoxFuture;
use sysdeck_core::{
    dbus::{UnitAction, ZbusSystemd},
    units::Enablement,
};
use tokio::sync::OnceCell;

use crate::model::Snapshot;

pub trait Systemd: Send + Sync + 'static {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, String>>;
    fn control(&self, unit: &str, action: UnitAction) -> BoxFuture<'_, Result<(), String>>;
    fn enablement(&self, unit: &str, change: Enablement) -> BoxFuture<'_, Result<(), String>>;
}

/// systemd on the system bus. The connection is made the first time it is needed.
#[derive(Default)]
pub struct Bus {
    client: OnceCell<ZbusSystemd>,
}

impl Bus {
    async fn client(&self) -> Result<&ZbusSystemd, String> {
        self.client
            .get_or_try_init(ZbusSystemd::system)
            .await
            .map_err(|e| e.to_string())
    }
}

impl Systemd for Bus {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, String>> {
        Box::pin(async move {
            let client = self.client().await?;
            let services = client.list_services().await.map_err(|e| e.to_string())?;
            // Timers are a bonus: a failure to read them leaves the services in place.
            let timers = client.list_timers().await.unwrap_or_default();
            Ok(Snapshot { services, timers })
        })
    }

    fn control(&self, unit: &str, action: UnitAction) -> BoxFuture<'_, Result<(), String>> {
        let unit = unit.to_owned();
        Box::pin(async move {
            let client = self.client().await?;
            client
                .control(&unit, action, true)
                .await
                .map_err(|e| e.to_string())
        })
    }

    fn enablement(&self, unit: &str, change: Enablement) -> BoxFuture<'_, Result<(), String>> {
        let unit = unit.to_owned();
        Box::pin(async move {
            let client = self.client().await?;
            client
                .set_enablement(&unit, change, true)
                .await
                .map_err(|e| e.to_string())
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
                .any(|s| s.name.ends_with(".service"))
        );
        assert!(snapshot.timers.iter().all(|t| t.name.ends_with(".timer")));
    }
}
