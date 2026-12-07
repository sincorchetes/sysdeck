//! D-Bus client helpers for `org.freedesktop.bolt` (`boltd`, system bus).

use std::collections::HashMap;

use zbus::{
    Connection, OwnedObjectPath, OwnedVariant, Proxy,
    fdo::PropertiesProxy,
    names::InterfaceName,
    proxy::{CacheProperties, MethodFlags},
};

use super::Trouble;
use crate::{
    model::{BoltDevice, BoltState, BoltStatus, MAX_BOLT, clean},
    safety::{BoltPin, valid_bolt_path, valid_bolt_uid},
};

pub(super) const BOLT_SERVICE: &str = "org.freedesktop.bolt";
pub(super) const BOLT_ROOT: &str = "/org/freedesktop/bolt";
const BOLT_DOMAIN_PREFIX: &str = "/org/freedesktop/bolt/domains/";
const IF_MANAGER: &str = "org.freedesktop.bolt1.Manager";
const IF_DOMAIN: &str = "org.freedesktop.bolt1.Domain";
const IF_DEVICE: &str = "org.freedesktop.bolt1.Device";
const MAX_DOMAINS: usize = 8;

type Props = HashMap<String, OwnedVariant>;

pub(super) async fn read_bolt(conn: &Connection) -> Result<BoltState, Trouble> {
    let manager = match Proxy::new(conn, BOLT_SERVICE, BOLT_ROOT, IF_MANAGER).await {
        Ok(p) => p,
        Err(e) if is_missing(&e) => return Ok(BoltState::Absent),
        Err(e) => return Err(map_err(e)),
    };
    let paths: Vec<OwnedObjectPath> = match manager.call("ListDevices", &()).await {
        Ok(list) => list,
        Err(e) if is_missing(&e) => return Ok(BoltState::Absent),
        Err(e) => return Err(map_err(e)),
    };
    let mgr_props = get_all(conn, BOLT_ROOT, IF_MANAGER)
        .await
        .unwrap_or_default();
    let security_level = clean(str_prop(&mgr_props, "SecurityLevel"));
    let auth_mode = clean(str_prop(&mgr_props, "AuthMode"));
    let iommu = read_iommu(conn, &manager, &security_level).await;

    let mut devices = Vec::new();
    for path in paths
        .into_iter()
        .filter(|p| valid_bolt_path(p.as_str()))
        .take(MAX_BOLT)
    {
        if let Ok(props) = get_all(conn, path.as_str(), IF_DEVICE).await
            && let Some(dev) = parse_device(path.as_str(), &props)
        {
            devices.push(dev);
        }
    }
    devices.sort_by(|a, b| b.is_host.cmp(&a.is_host).then(a.uid.cmp(&b.uid)));
    Ok(BoltState::Active {
        security_level,
        auth_mode,
        iommu,
        devices,
    })
}

async fn read_iommu(conn: &Connection, manager: &Proxy<'_>, security_level: &str) -> Option<bool> {
    let Ok(domains) = manager
        .call::<_, _, Vec<OwnedObjectPath>>("ListDomains", &())
        .await
    else {
        return security_level.contains("iommu").then_some(true);
    };
    let mut seen = 0_usize;
    let mut all_protected = true;
    for path in domains
        .into_iter()
        .filter(|p| {
            let s = p.as_str();
            s.starts_with(BOLT_DOMAIN_PREFIX) && s.len() > BOLT_DOMAIN_PREFIX.len()
        })
        .take(MAX_DOMAINS)
    {
        if let Ok(props) = get_all(conn, path.as_str(), IF_DOMAIN).await
            && props.contains_key("Iommu")
        {
            seen += 1;
            all_protected &= bool_prop(&props, "Iommu");
        }
    }
    if seen > 0 {
        Some(all_protected)
    } else {
        security_level.contains("iommu").then_some(true)
    }
}

pub(super) async fn authorize(conn: &Connection, pin: &BoltPin) -> Result<(), Trouble> {
    verify_pin(conn, pin).await?;
    Proxy::new(conn, BOLT_SERVICE, pin.object_path.as_str(), IF_DEVICE)
        .await
        .map_err(map_err)?
        .call_with_flags::<_, _, ()>("Authorize", MethodFlags::ALLOW_INTERACTIVE_AUTH, &("none",))
        .await
        .map(|_| ())
        .map_err(map_err)
}

pub(super) async fn enroll(conn: &Connection, pin: &BoltPin) -> Result<(), Trouble> {
    verify_pin(conn, pin).await?;
    Proxy::new(conn, BOLT_SERVICE, BOLT_ROOT, IF_MANAGER)
        .await
        .map_err(map_err)?
        .call_with_flags::<_, _, OwnedObjectPath>(
            "EnrollDevice",
            MethodFlags::ALLOW_INTERACTIVE_AUTH,
            &(pin.uid.as_str(), "default", "none"),
        )
        .await
        .map(|_| ())
        .map_err(map_err)
}

pub(super) async fn forget(conn: &Connection, pin: &BoltPin) -> Result<(), Trouble> {
    verify_pin(conn, pin).await?;
    Proxy::new(conn, BOLT_SERVICE, BOLT_ROOT, IF_MANAGER)
        .await
        .map_err(map_err)?
        .call_with_flags::<_, _, ()>(
            "ForgetDevice",
            MethodFlags::ALLOW_INTERACTIVE_AUTH,
            &(pin.uid.as_str(),),
        )
        .await
        .map(|_| ())
        .map_err(map_err)
}

async fn verify_pin(conn: &Connection, pin: &BoltPin) -> Result<(), Trouble> {
    if !valid_bolt_path(&pin.object_path) || !valid_bolt_uid(&pin.uid) {
        return Err(Trouble::Other(
            "refused unexpected Thunderbolt path or UID".into(),
        ));
    }
    let props = get_all(conn, &pin.object_path, IF_DEVICE)
        .await
        .map_err(map_err)?;
    let live = parse_device(&pin.object_path, &props)
        .ok_or_else(|| Trouble::Other("Thunderbolt device is no longer valid".into()))?;
    if live.is_host {
        return Err(Trouble::Other(
            "refused to modify Thunderbolt host controller".into(),
        ));
    }
    if live.uid != pin.uid {
        return Err(Trouble::Other(
            "Thunderbolt device UID changed before confirmation; aborted".into(),
        ));
    }
    Ok(())
}

async fn get_all(conn: &Connection, path: &str, iface: &'static str) -> zbus::Result<Props> {
    PropertiesProxy::builder(conn)
        .destination(BOLT_SERVICE)
        .path(path.to_owned())
        .cache_properties(CacheProperties::No)
        .build()
        .await?
        .get_all(InterfaceName::from_static_str_unchecked(iface))
        .await
        .map_err(Into::into)
}

fn parse_device(path: &str, p: &Props) -> Option<BoltDevice> {
    let uid = str_prop(p, "Uid");
    if !valid_bolt_uid(uid) {
        return None;
    }
    Some(BoltDevice {
        object_path: path.to_owned(),
        uid: uid.to_owned(),
        name: clean(str_prop(p, "Name")),
        vendor: clean(str_prop(p, "Vendor")),
        is_host: str_prop(p, "Type") == "host",
        status: BoltStatus::parse(str_prop(p, "Status")),
        stored: bool_prop(p, "Stored"),
        policy: clean(str_prop(p, "Policy")),
        generation: u32_prop(p, "Generation").unwrap_or(0),
    })
}

fn str_prop<'a>(p: &'a Props, k: &str) -> &'a str {
    p.get(k)
        .and_then(|v| v.downcast_ref::<&str>().ok())
        .unwrap_or("")
}

fn bool_prop(p: &Props, k: &str) -> bool {
    p.get(k)
        .and_then(|v| v.downcast_ref::<bool>().ok())
        .unwrap_or(false)
}

fn u32_prop(p: &Props, k: &str) -> Option<u32> {
    p.get(k).and_then(|v| v.downcast_ref::<u32>().ok())
}

pub(super) fn is_missing(error: &zbus::Error) -> bool {
    match error {
        zbus::Error::FDO(e) => matches!(
            **e,
            zbus::fdo::Error::ServiceUnknown(_) | zbus::fdo::Error::NameHasNoOwner(_)
        ),
        zbus::Error::MethodError(name, _, _) => matches!(
            name.as_str(),
            "org.freedesktop.DBus.Error.ServiceUnknown"
                | "org.freedesktop.DBus.Error.NameHasNoOwner"
        ),
        _ => false,
    }
}

pub(super) fn is_auth_denied(error: &zbus::Error) -> bool {
    match error {
        zbus::Error::FDO(e) => matches!(
            **e,
            zbus::fdo::Error::AccessDenied(_)
                | zbus::fdo::Error::AuthFailed(_)
                | zbus::fdo::Error::InteractiveAuthorizationRequired(_)
        ),
        zbus::Error::MethodError(name, _, _) => {
            name.as_str().contains("AccessDenied")
                || name.as_str().contains("NotAuthorized")
                || name.as_str().contains("InteractiveAuthorizationRequired")
        }
        _ => false,
    }
}

pub(super) fn map_err(error: zbus::Error) -> Trouble {
    match error {
        zbus::Error::MethodError(_, Some(msg), _) if !msg.is_empty() => Trouble::Other(clean(&msg)),
        other => {
            let text = other.to_string();
            let words = text.split_once(": ").map_or(text.as_str(), |(_, r)| r);
            Trouble::Other(clean(words))
        }
    }
}
