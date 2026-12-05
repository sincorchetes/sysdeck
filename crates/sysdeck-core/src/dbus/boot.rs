//! Reading from a systemd manager the moments its boot and its units have.

use std::collections::HashMap;

use futures_util::{StreamExt, TryStreamExt, stream};
use zbus::{
    OwnedObjectPath, OwnedVariant, fdo::PropertiesProxy, names::InterfaceName,
    proxy::CacheProperties,
};

use super::{ManagerProxy, ZbusSystemd};
use crate::{
    boot::{BootStamps, UnitTimes},
    units::{MAX_UNITS, clean},
};

const SERVICE: &str = "org.freedesktop.systemd1";
const MANAGER_PATH: &str = "/org/freedesktop/systemd1";
/// Units asked about at the same time.
const AT_ONCE: usize = 32;
/// Most units one unit is taken to be ordered after.
const MAX_AFTER: usize = 1024;

type Properties = HashMap<String, OwnedVariant>;

impl ZbusSystemd {
    /// The moments of the manager and of every unit it has loaded.
    pub async fn boot_times(&self) -> zbus::Result<(BootStamps, Vec<UnitTimes>)> {
        let manager = self
            .all_properties(MANAGER_PATH, "org.freedesktop.systemd1.Manager")
            .await?;
        let listed = ManagerProxy::new(&self.conn).await?.list_units().await?;
        let units = stream::iter(listed.into_iter().take(MAX_UNITS))
            .map(|unit| self.unit_times(unit.name, unit.path))
            .buffer_unordered(AT_ONCE)
            .try_collect()
            .await?;
        Ok((stamps(&manager), units))
    }

    /// The unit `default.target` stands for, by the name it is listed under.
    pub async fn default_unit(&self) -> zbus::Result<String> {
        let path = ManagerProxy::new(&self.conn)
            .await?
            .load_unit("default.target")
            .await?;
        let all = self
            .all_properties(path.as_str(), "org.freedesktop.systemd1.Unit")
            .await?;
        let id = all.get("Id").and_then(|v| <&str>::try_from(&**v).ok());
        Ok(clean(id.unwrap_or("default.target")))
    }

    async fn unit_times(&self, name: String, path: OwnedObjectPath) -> zbus::Result<UnitTimes> {
        let all = self
            .all_properties(path.as_str(), "org.freedesktop.systemd1.Unit")
            .await?;
        let mut after = all
            .get("After")
            .and_then(|v| Vec::<String>::try_from(v.try_clone().ok()?).ok())
            .unwrap_or_default();
        after.truncate(MAX_AFTER);
        Ok(UnitTimes {
            name: clean(&name),
            activating: number(&all, "InactiveExitTimestampMonotonic"),
            activated: number(&all, "ActiveEnterTimestampMonotonic"),
            deactivated: number(&all, "InactiveEnterTimestampMonotonic"),
            after: after.iter().map(|a| clean(a)).collect(),
        })
    }

    async fn all_properties(
        &self,
        path: &str,
        interface: &'static str,
    ) -> zbus::Result<Properties> {
        let all = PropertiesProxy::builder(&self.conn)
            .destination(SERVICE)
            .path(path.to_owned())
            .cache_properties(CacheProperties::No)
            .build()
            .await?
            .get_all(InterfaceName::from_static_str_unchecked(interface))
            .await?;
        Ok(all)
    }
}

fn number(properties: &Properties, key: &str) -> u64 {
    properties
        .get(key)
        .and_then(|v| u64::try_from(&**v).ok())
        .unwrap_or(0)
}

fn stamps(manager: &Properties) -> BootStamps {
    BootStamps {
        firmware: number(manager, "FirmwareTimestampMonotonic"),
        loader: number(manager, "LoaderTimestampMonotonic"),
        initrd: number(manager, "InitRDTimestampMonotonic"),
        userspace: number(manager, "UserspaceTimestampMonotonic"),
        finish: number(manager, "FinishTimestampMonotonic"),
    }
}
