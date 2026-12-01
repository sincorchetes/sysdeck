//! Bluetooth networking, which BlueZ and NetworkManager do together.
//!
//! **Sharing** this machine's connection (the NAP profile): NetworkManager makes a bridge
//! that hands out addresses and shares the connection (`ipv4.method = shared`), and BlueZ
//! is told to put the devices that connect on that bridge (`NetworkServer1`).
//!
//! **Using** the network of a phone (the PANU profile): NetworkManager has a Bluetooth
//! device for each paired phone that offers it, and a profile that connects to it.
//!
//! Both are talked to from the unprivileged TUI: each of them asks polkit itself.

use std::{collections::HashMap, time::Duration};

use rust_i18n::t;
use zbus::{Connection, ObjectPath, OwnedObjectPath, OwnedVariant, Proxy, Variant};

use crate::bluez::describe;

pub(crate) mod share;
pub(crate) mod tether;

const SERVICE: &str = "org.freedesktop.NetworkManager";
const ROOT: &str = "/org/freedesktop/NetworkManager";
const MANAGER: &str = "org.freedesktop.NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
const SETTINGS: &str = "org.freedesktop.NetworkManager.Settings";
const PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// Every object of NetworkManager lives under here; a path outside it is never sent a call.
const OBJECTS: &str = "/org/freedesktop/NetworkManager/";
/// The state of a device that is connected.
const ACTIVATED: u32 = 100;
/// Most profiles and devices looked at: each one is a call, so the number is bounded.
const MOST: usize = 512;
/// How long a new bridge is waited for, and how often it is looked for.
const BRIDGE_WAIT: Duration = Duration::from_millis(250);
const BRIDGE_TRIES: u32 = 20;

/// The name of the bridge that carries the shared connection.
pub const BRIDGE: &str = "sysdeck-bt";

type Section = HashMap<&'static str, Variant<'static>>;
type NewProfile = HashMap<&'static str, Section>;
type Settings = HashMap<String, HashMap<String, OwnedVariant>>;

/// NetworkManager, as far as Bluetooth needs it.
pub struct Network<'a> {
    connection: &'a Connection,
}

impl<'a> Network<'a> {
    pub fn new(connection: &'a Connection) -> Self {
        Self { connection }
    }

    async fn proxy(&self, path: &str, interface: &'static str) -> Result<Proxy<'a>, String> {
        Proxy::new(self.connection, SERVICE, path.to_owned(), interface)
            .await
            .map_err(|e| describe(&e))
    }

    /// The object path of a device or profile of NetworkManager: valid, and under its tree.
    fn object(path: &str) -> Result<ObjectPath<'_>, String> {
        let valid = ObjectPath::try_from(path).map_err(|e| e.to_string())?;
        if path.starts_with(OBJECTS) {
            Ok(valid)
        } else {
            Err(format!("not a NetworkManager object: {path}"))
        }
    }

    async fn get(
        &self,
        path: &str,
        interface: &str,
        property: &str,
    ) -> Result<OwnedVariant, String> {
        self.proxy(path, PROPERTIES)
            .await?
            .call("Get", &(interface, property))
            .await
            .map_err(|e| describe(&e))
    }

    /// The device that has this interface name, if there is one.
    async fn device_named(&self, interface: &str) -> Option<String> {
        let path: OwnedObjectPath = self
            .proxy(ROOT, MANAGER)
            .await
            .ok()?
            .call("GetDeviceByIpIface", &(interface,))
            .await
            .ok()?;
        Some(path.to_string())
    }

    /// Whether the device is connected.
    async fn is_up(&self, device: &str) -> bool {
        let state = self.get(device, DEVICE, "State").await;
        state.is_ok_and(|v| v.downcast_ref::<u32>().is_ok_and(|s| s == ACTIVATED))
    }

    /// Whether the shared connection is up: its bridge is connected.
    pub async fn sharing(&self) -> bool {
        match self.device_named(BRIDGE).await {
            Some(device) => self.is_up(&device).await,
            None => false,
        }
    }

    /// The profile that is of `kind` and for which `matches` is true of its settings, or
    /// a new one made from `make`.
    async fn find_or_add(
        &self,
        kind: &str,
        matches: impl Fn(&Settings) -> bool,
        make: impl FnOnce() -> NewProfile,
    ) -> Result<String, String> {
        let manager = self.proxy(SETTINGS_PATH, SETTINGS).await?;
        let mut paths: Vec<OwnedObjectPath> = manager
            .call("ListConnections", &())
            .await
            .map_err(|e| describe(&e))?;
        paths.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        for path in paths.iter().take(MOST) {
            let settings = self.settings_of(path.as_str()).await;
            if let Some(settings) = settings
                && kind_of(&settings) == Some(kind)
                && matches(&settings)
            {
                return Ok(path.to_string());
            }
        }
        let added: OwnedObjectPath = manager
            .call("AddConnection", &(make(),))
            .await
            .map_err(|e| describe(&e))?;
        Ok(added.to_string())
    }

    async fn settings_of(&self, path: &str) -> Option<Settings> {
        self.proxy(path, PROFILE)
            .await
            .ok()?
            .call("GetSettings", &())
            .await
            .ok()
    }

    /// Activates a profile on a device (`/` lets NetworkManager choose or make it).
    async fn activate(&self, profile: &str, device: &str) -> Result<(), String> {
        let device = if device == "/" {
            ObjectPath::try_from("/").map_err(|e| e.to_string())?
        } else {
            Self::object(device)?
        };
        let any = ObjectPath::try_from("/").map_err(|e| e.to_string())?;
        self.proxy(ROOT, MANAGER)
            .await?
            .call::<_, _, OwnedObjectPath>(
                "ActivateConnection",
                &(Self::object(profile)?, device, any),
            )
            .await
            .map(|_| ())
            .map_err(|e| describe(&e))
    }

    /// Takes the device down.
    async fn disconnect(&self, device: &str) -> Result<(), String> {
        Self::object(device)?;
        self.proxy(device, DEVICE)
            .await?
            .call::<_, _, ()>("Disconnect", &())
            .await
            .map_err(|e| describe(&e))
    }
}

/// The type a profile says it is (`bridge`, `bluetooth`...).
fn kind_of(settings: &Settings) -> Option<&str> {
    settings
        .get("connection")?
        .get("type")?
        .downcast_ref::<&str>()
        .ok()
}

fn text(value: &str) -> Variant<'static> {
    Variant::from(value.to_owned())
}

#[cfg(test)]
mod tests;
