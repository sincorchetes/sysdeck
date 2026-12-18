//! The saved profiles of the fake NetworkManager, and how it describes a new one in its log.

use std::{collections::HashMap, sync::Mutex};

use zbus::{OwnedObjectPath, OwnedVariant, Variant, interface};

use super::{Calls, path};
use crate::parse::Properties;

pub const SETTINGS: &str = "/org/freedesktop/NetworkManager/Settings";
/// The profile of `home`, the only one saved.
pub const PROFILE: &str = "/org/freedesktop/NetworkManager/Settings/1";
/// The uuid of that profile.
pub const PROFILE_UUID: &str = "11111111-2222-3333-4444-555555555555";

pub type Settings = HashMap<String, Properties>;

fn owned<'a, T>(value: T) -> OwnedVariant
where
    Variant<'a>: From<T>,
{
    Variant::from(value).try_to_owned().expect("an owned value")
}

/// The profile of the hotspot of this machine, saved only when it is sharing.
pub const HOTSPOT_PROFILE: &str = "/org/freedesktop/NetworkManager/Settings/2";

pub struct FakeSettings {
    /// Whether the hotspot of this machine has a profile saved.
    pub sharing: bool,
}

#[interface(name = "org.freedesktop.NetworkManager.Settings")]
impl FakeSettings {
    fn list_connections(&self) -> Vec<OwnedObjectPath> {
        let hotspot = self.sharing.then(|| path(HOTSPOT_PROFILE));
        [path(PROFILE)].into_iter().chain(hotspot).collect()
    }
}

/// The saved profile of `home`. It keeps what it is given, like NetworkManager does, and
/// keeps its password apart, where `GetSettings` does not show it.
pub struct FakeProfile {
    settings: Mutex<Settings>,
    calls: Calls,
}

impl FakeProfile {
    /// The profile of the hotspot of this machine: an access point of its own, by its id.
    pub fn hotspot(calls: Calls) -> Self {
        let settings = HashMap::from([
            (
                "connection".to_owned(),
                HashMap::from([
                    ("type".to_owned(), owned("802-11-wireless".to_owned())),
                    ("id".to_owned(), owned(crate::model::HOTSPOT_ID.to_owned())),
                    ("uuid".to_owned(), owned("uuid-of-the-hotspot".to_owned())),
                ]),
            ),
            (
                "802-11-wireless".to_owned(),
                HashMap::from([
                    ("ssid".to_owned(), owned(b"lab".to_vec())),
                    ("mode".to_owned(), owned("ap".to_owned())),
                ]),
            ),
        ]);
        Self {
            settings: Mutex::new(settings),
            calls,
        }
    }

    pub fn new(calls: Calls) -> Self {
        let settings = HashMap::from([
            (
                "connection".to_owned(),
                HashMap::from([
                    ("type".to_owned(), owned("802-11-wireless".to_owned())),
                    ("uuid".to_owned(), owned(PROFILE_UUID.to_owned())),
                ]),
            ),
            (
                "802-11-wireless".to_owned(),
                HashMap::from([("ssid".to_owned(), owned(b"home".to_vec()))]),
            ),
            (
                "802-11-wireless-security".to_owned(),
                HashMap::from([("key-mgmt".to_owned(), owned("wpa-psk".to_owned()))]),
            ),
        ]);
        Self {
            settings: Mutex::new(settings),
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
        let secrets = HashMap::from([(
            "802-11-wireless-security".to_owned(),
            HashMap::from([("psk".to_owned(), owned("12345678".to_owned()))]),
        )]);
        secrets
            .into_iter()
            .filter(|(name, _)| *name == section)
            .collect()
    }

    /// Logs the password the new settings carry, which is what must not be lost.
    fn update(&self, settings: Settings) {
        let psk = settings
            .get("802-11-wireless-security")
            .and_then(|section| section.get("psk"))
            .and_then(|value| value.downcast_ref::<&str>().ok())
            .unwrap_or("-")
            .to_owned();
        self.calls.lock().unwrap().push(format!("Update psk={psk}"));
        *self.settings.lock().unwrap() = settings;
    }

    /// Logs `Delete`, and the id of the profile when it has one (the hotspot has).
    fn delete(&self) {
        let settings = self.settings.lock().unwrap();
        let id = settings
            .get("connection")
            .and_then(|section| section.get("id")?.downcast_ref::<&str>().ok());
        let line = id.map_or_else(|| "Delete".to_owned(), |id| format!("Delete {id}"));
        self.calls.lock().unwrap().push(line);
    }
}

/// A new profile as one line: its name, how it is secured and the password it carries.
pub fn describe(settings: &Settings) -> String {
    let ssid = settings
        .get("802-11-wireless")
        .and_then(|section| section.get("ssid")?.downcast_ref::<zbus::Array>().ok())
        .map(|array| {
            let bytes: Vec<u8> = array.iter().filter_map(|b| b.downcast_ref().ok()).collect();
            String::from_utf8_lossy(&bytes).into_owned()
        })
        .unwrap_or_default();
    let secured = |name: &str| {
        settings
            .get("802-11-wireless-security")
            .and_then(|section| section.get(name))
            .and_then(|value| value.downcast_ref::<&str>().ok())
            .unwrap_or("-")
            .to_owned()
    };
    format!("{ssid} {} {}", secured("key-mgmt"), secured("psk"))
}
