//! Proxies to the services this one talks to.

use zbus::{Connection, Proxy, proxy::CacheProperties};

use super::{LOGIN, LOGIN_MANAGER, LOGIN_PATH};

pub(super) async fn login(system: &Connection) -> zbus::Result<Proxy<'static>> {
    proxy(system, LOGIN, LOGIN_PATH, LOGIN_MANAGER).await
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
