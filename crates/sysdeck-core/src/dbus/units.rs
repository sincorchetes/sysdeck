//! Listing the services and timers of systemd and changing whether a unit starts at boot.
//! All over D-Bus: systemd asks polkit by itself (`manage-unit-files`).

use serde::Deserialize;
use zbus::{
    OwnedObjectPath,
    fdo::PropertiesProxy,
    names::InterfaceName,
    proxy::{CacheProperties, MethodFlags},
    zvariant::Type,
};

use super::{
    UnitError, ZbusSystemd,
    control::{error_of, flags_for},
};
use crate::units::{
    Enablement, Listed, MAX_TIMERS, ServiceEntry, TimerEntry, clean, is_unit_name, merge,
};

const SYSTEMD: &str = "org.freedesktop.systemd1";
const ROOT: &str = "/org/freedesktop/systemd1";
const MANAGER: &str = "org.freedesktop.systemd1.Manager";
const TIMER: &str = "org.freedesktop.systemd1.Timer";

#[derive(Debug, Deserialize, Type)]
struct Row {
    name: String,
    description: String,
    load: String,
    active: String,
    sub: String,
    _followed: String,
    path: OwnedObjectPath,
    _job: u32,
    _job_type: String,
    _job_path: OwnedObjectPath,
}

impl ZbusSystemd {
    async fn manager(&self) -> zbus::Result<zbus::Proxy<'static>> {
        zbus::Proxy::new(&self.conn, SYSTEMD, ROOT, MANAGER).await
    }

    async fn rows(&self) -> zbus::Result<Vec<Row>> {
        self.manager().await?.call("ListUnits", &()).await
    }

    /// Every service of the machine: those loaded now, and those that are only installed.
    pub async fn list_services(&self) -> zbus::Result<Vec<ServiceEntry>> {
        let manager = self.manager().await?;
        let files: Vec<(String, String)> = manager.call("ListUnitFiles", &()).await?;
        let listed = self
            .rows()
            .await?
            .into_iter()
            .map(|r| Listed {
                name: r.name,
                description: r.description,
                load: r.load,
                active: r.active,
                sub: r.sub,
            })
            .collect();
        Ok(merge(listed, files))
    }

    /// The timers loaded now, with when each fires next and last, soonest first.
    pub async fn list_timers(&self) -> zbus::Result<Vec<TimerEntry>> {
        let mut timers = Vec::new();
        for row in self.rows().await? {
            if !row.name.ends_with(".timer") || !is_unit_name(&row.name) {
                continue;
            }
            if timers.len() == MAX_TIMERS {
                break;
            }
            // A timer that goes away between the list and the read is skipped.
            if let Ok(timer) = self.read_timer(row.name, row.path.as_ref()).await {
                timers.push(timer);
            }
        }
        timers.sort_by_key(|t| (t.next.is_none(), t.next, t.name.clone()));
        Ok(timers)
    }

    async fn read_timer(
        &self,
        name: String,
        path: zbus::ObjectPath<'_>,
    ) -> zbus::Result<TimerEntry> {
        let properties = PropertiesProxy::builder(&self.conn)
            .destination(SYSTEMD)
            .path(path)
            .cache_properties(CacheProperties::No)
            .build()
            .await?;
        let all = properties
            .get_all(InterfaceName::from_static_str_unchecked(TIMER))
            .await?;
        let micros = |key: &str| {
            all.get(key)
                .and_then(|v| u64::try_from(&**v).ok())
                .filter(|v| *v > 0)
        };
        let activates = all
            .get("Unit")
            .and_then(|v| <&str>::try_from(&**v).ok())
            .map(clean)
            .unwrap_or_default();
        Ok(TimerEntry {
            name,
            activates,
            next: micros("NextElapseUSecRealtime"),
            last: micros("LastTriggerUSec"),
        })
    }

    /// Enables, disables, masks or unmasks the unit file `name`, and has systemd read its
    /// files again. The change is written to disk, so a configuration that is read-only (NixOS)
    /// refuses it, and systemd says so. With `interactive` polkit may ask for a password.
    pub async fn set_enablement(
        &self,
        name: &str,
        change: Enablement,
        interactive: bool,
    ) -> Result<(), UnitError> {
        if !is_unit_name(name) {
            return Err(UnitError::NotOffered);
        }
        let manager = self.manager().await.map_err(error_of)?;
        let flags = flags_for(interactive);
        let names = vec![name];
        match change {
            Enablement::Enable => call::<_, (bool, Vec<(String, String, String)>)>(
                &manager,
                "EnableUnitFiles",
                flags,
                &(names, false, false),
            )
            .await
            .map(|_| ()),
            Enablement::Disable => call::<_, Vec<(String, String, String)>>(
                &manager,
                "DisableUnitFiles",
                flags,
                &(names, false),
            )
            .await
            .map(|_| ()),
            Enablement::Mask => call::<_, Vec<(String, String, String)>>(
                &manager,
                "MaskUnitFiles",
                flags,
                &(names, false, false),
            )
            .await
            .map(|_| ()),
            Enablement::Unmask => call::<_, Vec<(String, String, String)>>(
                &manager,
                "UnmaskUnitFiles",
                flags,
                &(names, false),
            )
            .await
            .map(|_| ()),
        }
        .map_err(error_of)?;
        call::<_, ()>(&manager, "Reload", flags, &())
            .await
            .map_err(error_of)
    }
}

async fn call<B, R>(
    manager: &zbus::Proxy<'_>,
    method: &'static str,
    flags: MethodFlags,
    body: &B,
) -> zbus::Result<R>
where
    B: serde::ser::Serialize + zbus::zvariant::DynamicType,
    R: for<'d> Deserialize<'d> + Type,
{
    manager
        .call_with_flags(method, flags, body)
        .await?
        .ok_or_else(|| zbus::Error::Failure("systemd gave no answer".into()))
}
