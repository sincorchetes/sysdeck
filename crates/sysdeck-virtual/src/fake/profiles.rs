//! The saved profiles of the fake NetworkManager: they keep what they are given, like
//! NetworkManager does, and say in the log what is done to them.

use std::{
    collections::HashMap,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use zbus::{OwnedObjectPath, OwnedVariant, Variant, interface};

use super::{
    ADDED, BRIDGE_PROFILE, Calls, ETHERNET_PROFILE, GRE_PROFILE, MEMBER_PROFILE, MEMBER9_PROFILE,
    PPPOE_PROFILE, SAVED_PROFILE, VLAN_PROFILE, VXLAN_PROFILE, path,
};

pub type Settings = HashMap<String, HashMap<String, OwnedVariant>>;

fn owned<'a, T>(value: T) -> OwnedVariant
where
    Variant<'a>: From<T>,
{
    Variant::from(value).try_to_owned().expect("an owned value")
}

/// Settings made of text and numbers, by section.
pub fn settings(sections: Vec<(&str, Vec<(&str, OwnedVariant)>)>) -> Settings {
    sections
        .into_iter()
        .map(|(name, pairs)| {
            let section = pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
            (name.to_owned(), section)
        })
        .collect()
}

pub fn text(value: &str) -> OwnedVariant {
    owned(value.to_owned())
}

pub fn number(value: u32) -> OwnedVariant {
    owned(value)
}

pub struct FakeSettings {
    pub calls: Calls,
}

#[interface(name = "org.freedesktop.NetworkManager.Settings")]
impl FakeSettings {
    fn list_connections(&self) -> Vec<OwnedObjectPath> {
        [
            ETHERNET_PROFILE,
            BRIDGE_PROFILE,
            VLAN_PROFILE,
            MEMBER_PROFILE,
            SAVED_PROFILE,
            MEMBER9_PROFILE,
            PPPOE_PROFILE,
            GRE_PROFILE,
            VXLAN_PROFILE,
        ]
        .iter()
        .map(|p| path(p))
        .collect()
    }

    /// Logs what is saved: its type, its name and what it is a member of. A profile with
    /// "boom" in its name is refused, for what happens when a step fails.
    fn add_connection(&self, settings: Settings) -> zbus::fdo::Result<OwnedObjectPath> {
        let text = |section: &str, key: &str| {
            settings
                .get(section)
                .and_then(|s| s.get(key))
                .and_then(|v| v.downcast_ref::<&str>().ok())
                .unwrap_or("-")
                .to_owned()
        };
        let id = text("connection", "id");
        if id.contains("boom") {
            return Err(zbus::fdo::Error::Failed("boom".into()));
        }
        let number = |section: &str, key: &str| {
            settings
                .get(section)
                .and_then(|s| s.get(key))
                .and_then(|v| v.downcast_ref::<u32>().ok())
                .map_or_else(|| "-".to_owned(), |n| n.to_string())
        };
        let kind = text("connection", "type");
        let line = if kind == "ip-tunnel" || kind == "vxlan" {
            let (section, key) = if kind == "vxlan" {
                ("vxlan", "id")
            } else {
                ("ip-tunnel", "mode")
            };
            format!(
                "AddConnection {kind} {id} {key}={} local={} remote={} parent={}",
                number(section, key),
                text(section, "local"),
                text(section, "remote"),
                text(section, "parent"),
            )
        } else if kind == "pppoe" {
            format!(
                "AddConnection pppoe {id} parent={} user={} password={} service={}",
                text("pppoe", "parent"),
                text("pppoe", "username"),
                text("pppoe", "password"),
                text("pppoe", "service"),
            )
        } else {
            format!(
                "AddConnection {} {id} master={} parent={}",
                text("connection", "type"),
                text("connection", "master"),
                text("vlan", "parent"),
            )
        };
        self.calls.lock().unwrap().push(line);
        Ok(path(ADDED))
    }
}

/// A saved profile. It keeps what it is given and logs what is done to it.
pub struct FakeProfile {
    settings: Mutex<Settings>,
    calls: Calls,
    reads: AtomicUsize,
}

/// A line of the log that makes every profile that was read once answer with the uuid of
/// another profile from then on: its object path was handed out again after being listed.
pub const REUSED: &str = "path reused";

/// The uuid every fake profile is given, from its name (`uuid-br0`).
pub fn uuid_of(id: &str) -> String {
    format!("uuid-{id}")
}

impl FakeProfile {
    pub fn new(mut settings: Settings, calls: Calls) -> Self {
        let id = settings
            .get("connection")
            .and_then(|connection| connection.get("id")?.downcast_ref::<&str>().ok())
            .map(uuid_of);
        if let (Some(uuid), Some(connection)) = (id, settings.get_mut("connection")) {
            connection.insert("uuid".to_owned(), owned(uuid));
        }
        Self {
            settings: Mutex::new(settings),
            calls,
            reads: AtomicUsize::new(0),
        }
    }

    fn id(&self) -> String {
        self.settings.lock().unwrap()["connection"]
            .get("id")
            .and_then(|v| v.downcast_ref::<&str>().ok())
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
        let mut settings = copy(&self.settings.lock().unwrap());
        let read_before = self.reads.fetch_add(1, Ordering::SeqCst) > 0;
        let reused = self.calls.lock().unwrap().iter().any(|line| line == REUSED);
        if let (true, Some(connection)) = (read_before && reused, settings.get_mut("connection")) {
            connection.insert("uuid".to_owned(), owned("uuid-of-a-stranger".to_owned()));
        }
        settings
    }

    fn update(&self, settings: Settings) {
        self.calls.lock().unwrap().push("Update".into());
        *self.settings.lock().unwrap() = settings;
    }

    fn delete(&self) {
        let line = format!("Delete {}", self.id());
        self.calls.lock().unwrap().push(line);
    }
}
