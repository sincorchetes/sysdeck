//! Reading from a systemd manager the sandboxing settings of its services, to be scored by
//! [`crate::security`]. It only reads.

use std::collections::HashMap;

use futures_util::{StreamExt, TryStreamExt, stream};
use zbus::{OwnedVariant, fdo::PropertiesProxy, names::InterfaceName, proxy::CacheProperties};

use std::path::Path;

use super::{ManagerProxy, ZbusSystemd};
use crate::{
    security::{Audit, Settings, audit, mac, sort},
    units::{MAX_UNITS, clean},
};

const SERVICE_INTERFACE: &str = "org.freedesktop.systemd1.Service";
/// Services asked about at the same time.
const AT_ONCE: usize = 32;
/// Most names kept of a list such as the system calls of a filter.
const MAX_NAMES: usize = 1024;

const FLAGS: [&str; 17] = [
    "DynamicUser",
    "NoNewPrivileges",
    "PrivateDevices",
    "PrivateTmp",
    "PrivateNetwork",
    "ProtectKernelTunables",
    "ProtectKernelModules",
    "ProtectKernelLogs",
    "ProtectControlGroups",
    "ProtectClock",
    "ProtectHostname",
    "RestrictSUIDSGID",
    "RestrictRealtime",
    "LockPersonality",
    "MemoryDenyWriteExecute",
    "RemoveIPC",
    "PrivateMounts",
];
const TEXTS: [&str; 5] = [
    "User",
    "ProtectSystem",
    "ProtectHome",
    "ProtectProc",
    "ProcSubset",
];

/// What the manager of a user's session cannot do for a service, and `systemd-analyze security`
/// leaves out there: it runs as the user already (`User`), `RemoveIPC` has no effect on its
/// services, and it has no `CAP_SETPCAP` to bound capabilities with (`docs/design/packaging.md`).
/// They are not asked about, so they count neither for nor against the service.
const NOT_FOR_A_USER_MANAGER: [&str; 3] = ["User", "RemoveIPC", "CapabilityBoundingSet"];

/// Whether the setting is read from this manager.
fn applies(name: &str, user: bool) -> bool {
    !(user && NOT_FOR_A_USER_MANAGER.contains(&name))
}

type Properties = HashMap<String, OwnedVariant>;

impl ZbusSystemd {
    /// The exposure of every service the manager has loaded, the most exposed first, and the
    /// access control of the machine the confinement of each was judged by. `root` is where
    /// `/sys` and `/proc` are read from.
    pub async fn audit_services(&self, root: &Path) -> zbus::Result<Audit> {
        let mac = mac::detect(root);
        let listed = ManagerProxy::new(&self.conn).await?.list_units().await?;
        let services = listed
            .into_iter()
            .filter(|unit| unit.name.ends_with(".service"))
            .take(MAX_UNITS);
        let mut reports = stream::iter(services)
            .map(|unit| async move {
                let properties = self.service_properties(unit.path.as_str()).await?;
                let mut settings = settings(&properties, self.user);
                settings.confined = confinement(&properties, mac, root);
                Ok::<_, zbus::Error>(audit(&clean(&unit.name), &settings))
            })
            .buffer_unordered(AT_ONCE)
            .try_collect::<Vec<_>>()
            .await?;
        sort(&mut reports);
        Ok(Audit { mac, reports })
    }

    async fn service_properties(&self, path: &str) -> zbus::Result<Properties> {
        PropertiesProxy::builder(&self.conn)
            .destination("org.freedesktop.systemd1")
            .path(path.to_owned())
            .cache_properties(CacheProperties::No)
            .build()
            .await?
            .get_all(InterfaceName::from_static_str_unchecked(SERVICE_INTERFACE))
            .await
            .map_err(zbus::Error::from)
    }
}

/// What the properties say; whatever has another type than expected is left out.
fn settings(properties: &Properties, user: bool) -> Settings {
    let mut settings = Settings::default();
    for name in FLAGS.into_iter().filter(|name| applies(name, user)) {
        if let Some(on) = properties.get(name).and_then(|v| bool::try_from(&**v).ok()) {
            settings.flags.insert(name.to_owned(), on);
        }
    }
    for name in TEXTS.into_iter().filter(|name| applies(name, user)) {
        if let Some(text) = properties
            .get(name)
            .and_then(|v| <&str>::try_from(&**v).ok())
        {
            settings.texts.insert(name.to_owned(), clean(text));
        }
    }
    if applies("CapabilityBoundingSet", user) {
        settings.capabilities = properties
            .get("CapabilityBoundingSet")
            .and_then(|v| u64::try_from(&**v).ok());
    }
    settings.syscalls = filter(properties, "SystemCallFilter");
    settings.families = filter(properties, "RestrictAddressFamilies");
    settings.read_only = paths(properties, "ReadOnlyPaths");
    settings.inaccessible = paths(properties, "InaccessiblePaths");
    settings.tmpfs = properties
        .get("TemporaryFileSystem")
        .and_then(|v| Vec::<(String, String)>::try_from(v.try_clone().ok()?).ok())
        .map(|pairs| {
            pairs
                .into_iter()
                .map(|(path, _)| path)
                .take(MAX_NAMES)
                .map(|p| clean(&p))
                .collect()
        });
    settings.namespaces = properties
        .get("RestrictNamespaces")
        .and_then(|v| u64::try_from(&**v).ok());
    settings.read_write = paths(properties, "ReadWritePaths");
    settings.umask = properties
        .get("UMask")
        .and_then(|v| u32::try_from(&**v).ok());
    settings
}

/// Whether the access control confines the main process of the service; `None` when the
/// machine has none, the service is not running or the kernel gives no label.
fn confinement(properties: &Properties, mac: mac::Mac, root: &Path) -> Option<bool> {
    let pid = properties
        .get("MainPID")
        .and_then(|v| u32::try_from(&**v).ok())
        .filter(|pid| *pid != 0)?;
    mac::confined(mac, &mac::label(root, pid)?)
}

/// A `(bas)` property: whether it is an allow list, and the names in it.
fn filter(properties: &Properties, name: &str) -> Option<(bool, Vec<String>)> {
    let value = properties.get(name)?.try_clone().ok()?;
    let (allow, mut names) = <(bool, Vec<String>)>::try_from(value).ok()?;
    names.truncate(MAX_NAMES);
    Some((allow, names.iter().map(|n| clean(n)).collect()))
}

/// A list of paths, each without the `-` or `+` that may come first.
fn paths(properties: &Properties, name: &str) -> Option<Vec<String>> {
    let list = Vec::<String>::try_from(properties.get(name)?.try_clone().ok()?).ok()?;
    Some(
        list.iter()
            .take(MAX_NAMES)
            .map(|p| clean(p.trim_start_matches(['-', '+'])))
            .collect(),
    )
}

#[cfg(test)]
mod tests;
