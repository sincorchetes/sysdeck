//! The saved profiles of the fake NetworkManager: they keep what they are given, keep their
//! secrets apart (where `GetSettings` does not show them), and say in the log what is done.

use std::{collections::HashMap, sync::Mutex};

use zbus::{OwnedObjectPath, OwnedVariant, Variant, interface};

use super::{ADDED, Calls, GSM_PROFILE, OTHER_PROFILE, path};

pub type Settings = HashMap<String, HashMap<String, OwnedVariant>>;

/// The uuid every fake profile is given, from its name (`uuid-Orange`).
pub fn uuid_of(id: &str) -> String {
    format!("uuid-{id}")
}

fn owned<'a, T>(value: T) -> OwnedVariant
where
    Variant<'a>: From<T>,
{
    Variant::from(value).try_to_owned().expect("an owned value")
}

pub fn text(value: &str) -> OwnedVariant {
    owned(value.to_owned())
}

pub fn section(pairs: Vec<(&str, OwnedVariant)>) -> HashMap<String, OwnedVariant> {
    pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

fn read(settings: &Settings, section: &str, key: &str) -> String {
    settings
        .get(section)
        .and_then(|s| s.get(key))
        .and_then(|v| v.downcast_ref::<&str>().ok())
        .unwrap_or("-")
        .to_owned()
}

pub struct FakeSettings {
    pub calls: Calls,
}

#[interface(name = "org.freedesktop.NetworkManager.Settings")]
impl FakeSettings {
    fn list_connections(&self) -> Vec<OwnedObjectPath> {
        vec![path(OTHER_PROFILE), path(GSM_PROFILE)]
    }

    /// Logs what is saved, with the secrets it carries.
    fn add_connection(&self, settings: Settings) -> OwnedObjectPath {
        let line = format!(
            "AddConnection {} {} apn={} password={} pin={}",
            read(&settings, "connection", "type"),
            read(&settings, "connection", "id"),
            read(&settings, "gsm", "apn"),
            read(&settings, "gsm", "password"),
            read(&settings, "gsm", "pin"),
        );
        self.calls.lock().unwrap().push(line);
        path(ADDED)
    }
}

/// A saved profile with secrets of its own.
pub struct FakeProfile {
    settings: Mutex<Settings>,
    secrets: Settings,
    calls: Calls,
}

impl FakeProfile {
    pub fn new(mut settings: Settings, secrets: Settings, calls: Calls) -> Self {
        let uuid = uuid_of(&read(&settings, "connection", "id"));
        if let Some(connection) = settings.get_mut("connection") {
            connection.insert("uuid".to_owned(), text(&uuid));
        }
        Self {
            settings: Mutex::new(settings),
            secrets,
            calls,
        }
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

    /// Logs what the profile says now and the secrets it carries: they must not be lost.
    fn update(&self, settings: Settings) {
        let line = format!(
            "Update {} apn={} password={} pin={}",
            read(&settings, "connection", "id"),
            read(&settings, "gsm", "apn"),
            read(&settings, "gsm", "password"),
            read(&settings, "gsm", "pin"),
        );
        self.calls.lock().unwrap().push(line);
        *self.settings.lock().unwrap() = settings;
    }

    fn delete(&self) {
        let line = format!(
            "Delete {}",
            read(&self.settings.lock().unwrap(), "connection", "id")
        );
        self.calls.lock().unwrap().push(line);
    }
}
