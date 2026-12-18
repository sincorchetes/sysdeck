//! The saved profiles of the fake NetworkManager: the one of `eth0`, a bond with its mode,
//! and the profile that makes `eth1` a member of that bond. Adding and deleting is logged.

use std::{
    collections::HashMap,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use zbus::{OwnedObjectPath, OwnedVariant, interface};

use super::{Calls, dict, owned, path};

pub const SETTINGS: &str = "/org/freedesktop/NetworkManager/Settings";
pub const PROFILE: &str = "/org/freedesktop/NetworkManager/Settings/1";
pub const BOND_PROFILE: &str = "/org/freedesktop/NetworkManager/Settings/2";
pub const SLAVE_PROFILE: &str = "/org/freedesktop/NetworkManager/Settings/3";
const ADDED: &str = "/org/freedesktop/NetworkManager/Settings/9";

pub type Settings = HashMap<String, HashMap<String, OwnedVariant>>;

pub struct FakeSettings {
    pub calls: Calls,
}

#[interface(name = "org.freedesktop.NetworkManager.Settings")]
impl FakeSettings {
    fn list_connections(&self) -> Vec<OwnedObjectPath> {
        vec![path(PROFILE), path(BOND_PROFILE), path(SLAVE_PROFILE)]
    }

    /// Logs what kind of profile it is, its name and the bond it joins, if any.
    fn add_connection(&self, settings: Settings) -> OwnedObjectPath {
        let connection = &settings["connection"];
        let text = |key: &str| {
            connection
                .get(key)
                .and_then(|v| v.downcast_ref::<&str>().ok())
                .unwrap_or("-")
                .to_owned()
        };
        let line = format!(
            "AddConnection {} {} {}",
            text("type"),
            text("id"),
            text("master")
        );
        self.calls.lock().unwrap().push(line);
        path(ADDED)
    }
}

/// A saved profile. It keeps what it is given, like NetworkManager does.
pub struct FakeProfile {
    settings: Mutex<Settings>,
    calls: Calls,
    reads: AtomicUsize,
}

/// A line of the log that makes every profile that was read once answer with the uuid of
/// another profile from then on: its object path was handed out again after being listed.
pub const REUSED: &str = "path reused";

/// The uuid every fake profile is given, from its name (`uuid-bond0`).
pub fn uuid_of(id: &str) -> String {
    format!("uuid-{id}")
}

impl FakeProfile {
    fn with(pairs: Vec<(&str, Vec<(&str, OwnedVariant)>)>, calls: Calls) -> Self {
        let mut settings: Settings = pairs
            .into_iter()
            .map(|(section, entries)| (section.to_owned(), dict(entries)))
            .collect();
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

    /// The profile of `eth0`.
    pub fn wired(calls: Calls) -> Self {
        Self::with(
            vec![(
                "connection",
                vec![
                    ("type", owned("802-3-ethernet")),
                    ("interface-name", owned("eth0")),
                ],
            )],
            calls,
        )
    }

    /// A bond called `bond0` in `active-backup` mode.
    pub fn bond(calls: Calls) -> Self {
        let options = HashMap::from([("mode".to_owned(), "active-backup".to_owned())]);
        Self::with(
            vec![
                (
                    "connection",
                    vec![
                        ("type", owned("bond")),
                        ("id", owned("bond0")),
                        ("interface-name", owned("bond0")),
                    ],
                ),
                ("bond", vec![("options", owned(options))]),
            ],
            calls,
        )
    }

    /// What makes `eth1` a member of `bond0`.
    pub fn member(calls: Calls) -> Self {
        Self::with(
            vec![(
                "connection",
                vec![
                    ("type", owned("802-3-ethernet")),
                    ("id", owned("bond0 slave eth1")),
                    ("interface-name", owned("eth1")),
                    ("master", owned("bond0")),
                    ("slave-type", owned("bond")),
                ],
            )],
            calls,
        )
    }

    fn id(&self) -> String {
        let settings = self.settings.lock().unwrap();
        settings
            .get("connection")
            .and_then(|c| c.get("id"))
            .and_then(|v| v.downcast_ref::<&str>().ok())
            .unwrap_or("-")
            .to_owned()
    }
}

#[interface(name = "org.freedesktop.NetworkManager.Settings.Connection")]
impl FakeProfile {
    fn get_settings(&self) -> Settings {
        let mut copy: Settings = self
            .settings
            .lock()
            .unwrap()
            .iter()
            .map(|(name, section)| {
                let copy = section
                    .iter()
                    .map(|(k, v)| (k.clone(), v.try_clone().expect("a copy")))
                    .collect();
                (name.clone(), copy)
            })
            .collect();
        let read_before = self.reads.fetch_add(1, Ordering::SeqCst) > 0;
        let reused = self.calls.lock().unwrap().iter().any(|line| line == REUSED);
        if let (true, Some(connection)) = (read_before && reused, copy.get_mut("connection")) {
            connection.insert("uuid".to_owned(), owned("uuid-of-a-stranger"));
        }
        copy
    }

    fn update(&self, settings: Settings) {
        let login = settings
            .get("802-1x")
            .and_then(|section| section.get("identity")?.downcast_ref::<&str>().ok())
            .map(|identity| format!("Update login={identity}"));
        self.calls
            .lock()
            .unwrap()
            .push(login.unwrap_or_else(|| "Update".into()));
        *self.settings.lock().unwrap() = settings;
    }

    fn delete(&self) {
        let line = format!("Delete {}", self.id());
        self.calls.lock().unwrap().push(line);
    }
}
