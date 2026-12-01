//! Per-unit resource accounting read from systemd.

use std::collections::HashMap;

use zbus::{ObjectPath, OwnedVariant, fdo::PropertiesProxy, names::InterfaceName};

use super::{ManagerProxy, ZbusSystemd};
use crate::{
    limit::Limits,
    usage::{UnitUsage, accounted},
};

const SYSTEMD: &str = "org.freedesktop.systemd1";

/// The kinds of unit that own a cgroup: the suffix of their name and the D-Bus interface
/// that holds their accounting. A service is a program, a scope is a group of programs
/// that someone else started, and a slice groups the other two.
const KINDS: [(&str, &str); 3] = [
    (".service", "org.freedesktop.systemd1.Service"),
    (".scope", "org.freedesktop.systemd1.Scope"),
    (".slice", "org.freedesktop.systemd1.Slice"),
];

impl ZbusSystemd {
    /// Accounting values of every running service.
    ///
    /// A service that stops between the listing and the read is skipped, not an error.
    pub async fn service_usage(&self) -> zbus::Result<Vec<UnitUsage>> {
        self.usage_of(&KINDS[..1]).await
    }

    /// Accounting values of every running service, scope and slice that has a cgroup:
    /// what the tree of cgroups is made of. A cgroup's values include those inside it.
    pub async fn cgroup_usage(&self) -> zbus::Result<Vec<UnitUsage>> {
        let mut units = self.usage_of(&KINDS).await?;
        units.retain(|unit| !unit.cgroup.is_empty());
        Ok(units)
    }

    async fn usage_of(&self, kinds: &[(&str, &'static str)]) -> zbus::Result<Vec<UnitUsage>> {
        let manager = ManagerProxy::new(&self.conn).await?;
        let mut out = Vec::new();
        for unit in manager.list_units().await? {
            if unit.active_state != "active" {
                continue;
            }
            let Some((_, interface)) = kinds.iter().find(|(suffix, _)| unit.name.ends_with(suffix))
            else {
                continue;
            };
            if let Ok(usage) = self
                .read_usage(unit.name, unit.path.as_ref(), interface)
                .await
            {
                out.push(usage);
            }
        }
        Ok(out)
    }

    async fn read_usage(
        &self,
        name: String,
        path: ObjectPath<'_>,
        interface: &'static str,
    ) -> zbus::Result<UnitUsage> {
        let props = PropertiesProxy::builder(&self.conn)
            .destination(SYSTEMD)
            .path(path)
            .build()
            .await?
            .get_all(InterfaceName::from_static_str_unchecked(interface))
            .await?;
        Ok(UnitUsage {
            name,
            cgroup: text(&props, "ControlGroup"),
            limits: Limits::from_raw(
                raw(&props, "CPUWeight"),
                raw(&props, "IOWeight"),
                raw(&props, "MemoryMax"),
                raw(&props, "MemoryHigh"),
                raw(&props, "TasksMax"),
            ),
            cpu_nsec: number(&props, "CPUUsageNSec"),
            memory_bytes: number(&props, "MemoryCurrent"),
            tasks: number(&props, "TasksCurrent"),
            io_read_bytes: number(&props, "IOReadBytes"),
            io_write_bytes: number(&props, "IOWriteBytes"),
            ip_in_bytes: number(&props, "IPIngressBytes"),
            ip_out_bytes: number(&props, "IPEgressBytes"),
            ..UnitUsage::default()
        })
    }
}

fn number(props: &HashMap<String, OwnedVariant>, key: &str) -> Option<u64> {
    accounted(raw(props, key))
}

/// A number property as systemd says it, `u64::MAX` (its "not set") when it has none.
fn raw(props: &HashMap<String, OwnedVariant>, key: &str) -> u64 {
    props
        .get(key)
        .and_then(|v| v.downcast_ref::<u64>().ok())
        .unwrap_or(u64::MAX)
}

/// A string property; empty when systemd does not have it.
fn text(props: &HashMap<String, OwnedVariant>, key: &str) -> String {
    props
        .get(key)
        .and_then(|v| v.downcast_ref::<String>().ok())
        .unwrap_or_default()
}
