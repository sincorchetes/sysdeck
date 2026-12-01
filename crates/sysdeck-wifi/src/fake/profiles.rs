//! The saved profiles of the fake NetworkManager, and how it describes a new one in its log.

use std::collections::HashMap;

use zbus::{OwnedObjectPath, OwnedVariant, Variant, interface};

use super::{Calls, path};
use crate::parse::Properties;

pub const SETTINGS: &str = "/org/freedesktop/NetworkManager/Settings";
/// The profile of `home`, the only one saved.
pub const PROFILE: &str = "/org/freedesktop/NetworkManager/Settings/1";

pub type Settings = HashMap<String, Properties>;

fn owned<'a, T>(value: T) -> OwnedVariant
where
    Variant<'a>: From<T>,
{
    Variant::from(value).try_to_owned().expect("an owned value")
}

pub struct FakeSettings;

#[interface(name = "org.freedesktop.NetworkManager.Settings")]
impl FakeSettings {
    fn list_connections(&self) -> Vec<OwnedObjectPath> {
        vec![path(PROFILE)]
    }
}

pub struct FakeProfile {
    pub calls: Calls,
}

#[interface(name = "org.freedesktop.NetworkManager.Settings.Connection")]
impl FakeProfile {
    fn get_settings(&self) -> Settings {
        HashMap::from([
            (
                "connection".to_owned(),
                HashMap::from([("type".to_owned(), owned("802-11-wireless".to_owned()))]),
            ),
            (
                "802-11-wireless".to_owned(),
                HashMap::from([("ssid".to_owned(), owned(b"home".to_vec()))]),
            ),
        ])
    }

    fn delete(&self) {
        self.calls.lock().unwrap().push("Delete".into());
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
