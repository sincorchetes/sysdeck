//! Proxies to the services this one talks to.

use std::collections::HashMap;

use zbus::{Connection, OwnedVariant, Proxy, fdo, names::InterfaceName, proxy::CacheProperties};

use super::{LOGIN, LOGIN_MANAGER, LOGIN_PATH};

pub(super) async fn login(system: &Connection) -> zbus::Result<Proxy<'static>> {
    proxy(system, LOGIN, LOGIN_PATH, LOGIN_MANAGER).await
}

/// Every property of an interface, in one call: each call is a wake-up of this service.
pub(super) async fn properties(
    connection: &Connection,
    destination: &'static str,
    path: &'static str,
    interface: &'static str,
) -> zbus::Result<HashMap<String, OwnedVariant>> {
    fdo::PropertiesProxy::builder(connection)
        .destination(destination)
        .path(path)
        .cache_properties(CacheProperties::No)
        .build()
        .await?
        .get_all(InterfaceName::try_from(interface)?)
        .await
        .map_err(Into::into)
}

/// A property of a kind that must be there, from [`properties`].
pub(super) fn flag(properties: &HashMap<String, OwnedVariant>, name: &str) -> zbus::Result<bool> {
    let value = properties
        .get(name)
        .ok_or_else(|| zbus::Error::Failure(format!("{name:.40} is missing")))?;
    bool::try_from(value)
}

/// A proxy that asks every time: a cached answer could be the one from before the change.
pub(super) async fn proxy(
    connection: &Connection,
    destination: &'static str,
    path: &'static str,
    interface: &'static str,
) -> zbus::Result<Proxy<'static>> {
    zbus::proxy::Builder::new(connection)
        .destination(destination)
        .path(path)
        .interface(interface)
        .cache_properties(CacheProperties::No)
        .build()
        .await
}
