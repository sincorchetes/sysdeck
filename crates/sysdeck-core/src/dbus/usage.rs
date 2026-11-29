//! Per-service resource accounting read from systemd.

use std::collections::HashMap;

use zbus::{ObjectPath, OwnedVariant, fdo::PropertiesProxy, names::InterfaceName};

use super::{ManagerProxy, ZbusSystemd};
use crate::usage::{UnitUsage, accounted};

const SYSTEMD: &str = "org.freedesktop.systemd1";
const SERVICE_INTERFACE: &str = "org.freedesktop.systemd1.Service";

impl ZbusSystemd {
    /// Accounting values of every running service.
    ///
    /// A service that stops between the listing and the read is skipped, not an error.
    pub async fn service_usage(&self) -> zbus::Result<Vec<UnitUsage>> {
        let manager = ManagerProxy::new(&self.conn).await?;
        let mut out = Vec::new();
        for unit in manager.list_units().await? {
            if unit.name.ends_with(".service")
                && unit.active_state == "active"
                && let Ok(usage) = self.read_usage(unit.name, unit.path.as_ref()).await
            {
                out.push(usage);
            }
        }
        Ok(out)
    }

    async fn read_usage(&self, name: String, path: ObjectPath<'_>) -> zbus::Result<UnitUsage> {
        let props = PropertiesProxy::builder(&self.conn)
            .destination(SYSTEMD)
            .path(path)
            .build()
            .await?
            .get_all(InterfaceName::from_static_str_unchecked(SERVICE_INTERFACE))
            .await?;
        Ok(UnitUsage {
            name,
            cpu_nsec: number(&props, "CPUUsageNSec"),
            memory_bytes: number(&props, "MemoryCurrent"),
            tasks: number(&props, "TasksCurrent"),
            io_read_bytes: number(&props, "IOReadBytes"),
            io_write_bytes: number(&props, "IOWriteBytes"),
            ..UnitUsage::default()
        })
    }
}

fn number(props: &HashMap<String, OwnedVariant>, key: &str) -> Option<u64> {
    props
        .get(key)
        .and_then(|v| v.downcast_ref::<u64>().ok())
        .and_then(accounted)
}
