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
    Enablement, Listed, MAX_TIMERS, ServiceEntry, Targets, TimerEntry, clean, current_target,
    is_unit_name, merge,
};

const SYSTEMD: &str = "org.freedesktop.systemd1";
const ROOT: &str = "/org/freedesktop/systemd1";
const MANAGER: &str = "org.freedesktop.systemd1.Manager";
const TIMER: &str = "org.freedesktop.systemd1.Timer";
const UNIT: &str = "org.freedesktop.systemd1.Unit";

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

    /// The target this manager starts into and the one it has reached.
    pub async fn targets(&self) -> zbus::Result<Targets> {
        let default: String = self.manager().await?.call("GetDefaultTarget", &()).await?;
        let active: Vec<String> = self
            .rows()
            .await?
            .into_iter()
            .filter(|r| r.name.ends_with(".target") && r.active == "active")
            .map(|r| r.name)
            .collect();
        Ok(Targets {
            default: clean(&default),
            current: current_target(&active),
        })
    }

    /// Starts the service or timer `name`, as `systemctl start` does.
    pub async fn start(&self, name: &str, interactive: bool) -> Result<(), UnitError> {
        if !is_unit_name(name) {
            return Err(UnitError::NotOffered);
        }
        let manager = self.manager().await.map_err(error_of)?;
        call::<_, OwnedObjectPath>(
            &manager,
            "StartUnit",
            flags_for(interactive),
            &(name, "replace"),
        )
        .await
        .map(|_| ())
        .map_err(error_of)
    }

    /// Whether systemd took the unit `name` once it has read its file: None if it is loaded, else
    /// why it is not (a setting it does not understand, a missing program or service...). This
    /// is the check only systemd can do, after the ones sysdeck does before writing.
    pub async fn load_problem(&self, name: &str) -> Result<Option<String>, UnitError> {
        if !is_unit_name(name) {
            return Err(UnitError::NotOffered);
        }
        let manager = self.manager().await.map_err(error_of)?;
        let path: OwnedObjectPath = manager.call("LoadUnit", &(name,)).await.map_err(error_of)?;
        let all = PropertiesProxy::builder(&self.conn)
            .destination(SYSTEMD)
            .path(path.as_ref())
            .cache_properties(CacheProperties::No)
            .build()
            .await
            .map_err(error_of)?
            .get_all(InterfaceName::from_static_str_unchecked(UNIT))
            .await
            .map_err(|e| error_of(e.into()))?;
        let state = all
            .get("LoadState")
            .and_then(|v| <&str>::try_from(&**v).ok())
            .unwrap_or("unknown");
        if state == "loaded" {
            return Ok(None);
        }
        let error = all
            .get("LoadError")
            .and_then(|v| <(String, String)>::try_from(&**v).ok())
            .map(|(_, message)| clean(&message))
            .filter(|m| !m.is_empty());
        Ok(Some(error.unwrap_or_else(|| {
            format!("systemd loaded it as {}", clean(state))
        })))
    }

    /// Has the manager read its unit files again, as after a unit file was written.
    pub async fn reload(&self, interactive: bool) -> Result<(), UnitError> {
        let manager = self.manager().await.map_err(error_of)?;
        call::<_, ()>(&manager, "Reload", flags_for(interactive), &())
            .await
            .map_err(error_of)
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
            user: false,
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
