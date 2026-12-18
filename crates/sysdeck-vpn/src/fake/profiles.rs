//! The saved profiles of the fake NetworkManager: they keep what they are given, like
//! NetworkManager does, and keep their secrets apart, where `GetSettings` does not show them.

use std::{collections::HashMap, sync::Mutex};

use zbus::{OwnedObjectPath, OwnedVariant, interface};

use super::{ADDED, Calls, ETHERNET, HOME, WORK, dict, owned, path};

pub type Settings = HashMap<String, HashMap<String, OwnedVariant>>;

/// The uuid every fake profile is given, from its name (`uuid-work`).
pub fn uuid_of(id: &str) -> String {
    format!("uuid-{id}")
}

pub struct FakeSettings {
    pub calls: Calls,
}

#[interface(name = "org.freedesktop.NetworkManager.Settings")]
impl FakeSettings {
    fn list_connections(&self) -> Vec<OwnedObjectPath> {
        vec![path(HOME), path(ETHERNET), path(WORK)]
    }

    /// Logs the kind and the name of what is saved.
    fn add_connection(&self, settings: Settings) -> OwnedObjectPath {
        let text = |key: &str| {
            settings["connection"]
                .get(key)
                .and_then(|v| v.downcast_ref::<&str>().ok())
                .unwrap_or("-")
                .to_owned()
        };
        let line = format!("AddConnection {} {}", text("type"), text("id"));
        let mut calls = self.calls.lock().unwrap();
        calls.push(line);
        // Who owns the password of a VPN that has one: 2, nobody (asked each time); 1, an agent.
        let flags = settings
            .get("vpn")
            .and_then(|vpn| vpn.get("data"))
            .and_then(|data| data.try_clone().ok())
            .and_then(|data| HashMap::<String, String>::try_from(data).ok())
            .and_then(|data| data.get("password-flags").cloned());
        if let Some(flags) = flags {
            calls.push(format!("PasswordFlags {flags}"));
        }
        path(ADDED)
    }
}

/// A saved profile. It keeps what it is given, like NetworkManager does, and keeps its
/// secrets apart, where `GetSettings` does not show them.
pub struct FakeProfile {
    settings: Mutex<Settings>,
    secrets: Settings,
    calls: Calls,
}

impl FakeProfile {
    pub fn new(
        settings: Vec<(&str, Vec<(&str, OwnedVariant)>)>,
        secrets: Settings,
        calls: Calls,
    ) -> Self {
        let mut settings: Settings = settings
            .into_iter()
            .map(|(name, entries)| (name.to_owned(), dict(entries)))
            .collect();
        let id = settings["connection"]["id"]
            .downcast_ref::<&str>()
            .map(str::to_owned);
        if let (Ok(id), Some(connection)) = (id, settings.get_mut("connection")) {
            connection.insert("uuid".to_owned(), owned(uuid_of(&id)));
        }
        Self {
            settings: Mutex::new(settings),
            secrets,
            calls,
        }
    }

    fn id(&self) -> String {
        let settings = self.settings.lock().unwrap();
        settings["connection"]["id"]
            .downcast_ref::<&str>()
            .unwrap_or("-")
            .to_owned()
    }
}

fn copy(settings: &Settings) -> Settings {
    settings
        .iter()
        .map(|(name, section)| {
            let copy = section
                .iter()
                .map(|(k, v)| (k.clone(), v.try_clone().expect("a copy")))
                .collect();
            (name.clone(), copy)
        })
        .collect()
}

#[interface(name = "org.freedesktop.NetworkManager.Settings.Connection")]
impl FakeProfile {
    fn get_settings(&self) -> Settings {
        copy(&self.settings.lock().unwrap())
    }

    fn get_secrets(&self, section: String) -> Settings {
        copy(&self.secrets)
            .into_iter()
            .filter(|(name, _)| *name == section)
            .collect()
    }

    /// Logs the secrets the new settings carry, which is what must not be lost.
    fn update(&self, settings: Settings) {
        let secrets = settings
            .get("vpn")
            .and_then(|vpn| vpn.get("secrets"))
            .and_then(|v| v.downcast_ref::<&str>().ok())
            .unwrap_or("-")
            .to_owned();
        self.calls
            .lock()
            .unwrap()
            .push(format!("Update {} secrets={secrets}", self.id()));
        *self.settings.lock().unwrap() = settings;
    }

    fn delete(&self) {
        let line = format!("Delete {}", self.id());
        self.calls.lock().unwrap().push(line);
    }
}
