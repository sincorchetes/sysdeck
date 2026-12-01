//! The networking side of the fakes: what BlueZ offers (`NetworkServer1` on the adapter,
//! `Network1` on a phone) and a NetworkManager with a bridge, a Bluetooth device and
//! profiles, which logs what it is asked.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use zbus::{ObjectPath, OwnedObjectPath, OwnedVariant, interface};

use super::Calls;

pub const NM: &str = "org.freedesktop.NetworkManager";
pub const ROOT: &str = "/org/freedesktop/NetworkManager";
pub const SETTINGS: &str = "/org/freedesktop/NetworkManager/Settings";
pub const BRIDGE_DEVICE: &str = "/org/freedesktop/NetworkManager/Devices/7";
pub const PHONE_DEVICE: &str = "/org/freedesktop/NetworkManager/Devices/8";
pub const BRIDGE_PROFILE: &str = "/org/freedesktop/NetworkManager/Settings/5";
const ADDED: &str = "/org/freedesktop/NetworkManager/Settings/9";
const BRIDGE: &str = "sysdeck-bt";
/// The address of the phone, as BlueZ and NetworkManager both know it.
pub const PHONE_ADDRESS: &str = "AA:BB:CC:DD:EE:01";

type Settings = HashMap<String, HashMap<String, OwnedVariant>>;

fn path(text: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(text).expect("a valid path")
}

fn owned(text: &str) -> OwnedVariant {
    zbus::Variant::from(text.to_owned())
        .try_to_owned()
        .expect("an owned value")
}

/// `NetworkServer1` of the adapter.
pub struct NetworkServer {
    pub calls: Calls,
}

#[interface(name = "org.bluez.NetworkServer1")]
impl NetworkServer {
    fn register(&self, uuid: String, bridge: String) {
        self.calls
            .lock()
            .unwrap()
            .push(format!("Register {uuid} {bridge}"));
    }

    fn unregister(&self, uuid: String) {
        self.calls
            .lock()
            .unwrap()
            .push(format!("Unregister {uuid}"));
    }
}

/// `Network1` of a phone that offers its network.
pub struct PhoneNetwork;

#[interface(name = "org.bluez.Network1")]
impl PhoneNetwork {
    #[zbus(property)]
    fn connected(&self) -> bool {
        false
    }
}

/// What is up in the fake NetworkManager: the bridge appears when a profile is activated
/// with no device, and goes when it is disconnected.
pub struct Nm {
    pub bridge_up: Arc<AtomicBool>,
    pub calls: Calls,
}

#[interface(name = "org.freedesktop.NetworkManager")]
impl Nm {
    fn get_device_by_ip_iface(&self, name: String) -> zbus::fdo::Result<OwnedObjectPath> {
        if name == BRIDGE && self.bridge_up.load(Ordering::SeqCst) {
            Ok(path(BRIDGE_DEVICE))
        } else {
            Err(zbus::fdo::Error::Failed("no such device".into()))
        }
    }

    fn get_devices(&self) -> Vec<OwnedObjectPath> {
        vec![path(BRIDGE_DEVICE), path(PHONE_DEVICE)]
    }

    fn activate_connection(
        &self,
        profile: ObjectPath<'_>,
        device: ObjectPath<'_>,
        _specific: ObjectPath<'_>,
    ) -> OwnedObjectPath {
        self.calls
            .lock()
            .unwrap()
            .push(format!("Activate {profile} {device}"));
        if device.as_str() == "/" {
            self.bridge_up.store(true, Ordering::SeqCst);
        }
        path(ADDED)
    }
}

/// A device of the fake NetworkManager: a bridge or the phone.
pub struct NmDevice {
    pub kind: u32,
    pub state: Mutex<u32>,
    pub calls: Calls,
    pub bridge_up: Arc<AtomicBool>,
}

#[interface(name = "org.freedesktop.NetworkManager.Device")]
impl NmDevice {
    #[zbus(property)]
    fn device_type(&self) -> u32 {
        self.kind
    }

    #[zbus(property)]
    fn state(&self) -> u32 {
        if self.kind == 13 && !self.bridge_up.load(Ordering::SeqCst) {
            30
        } else {
            *self.state.lock().unwrap()
        }
    }

    fn disconnect(&self) {
        self.calls
            .lock()
            .unwrap()
            .push(format!("Disconnect {}", self.kind));
        if self.kind == 13 {
            self.bridge_up.store(false, Ordering::SeqCst);
        }
    }
}

/// `Device.Bluetooth` of the phone.
pub struct PhoneDevice;

#[interface(name = "org.freedesktop.NetworkManager.Device.Bluetooth")]
impl PhoneDevice {
    #[zbus(property)]
    fn hw_address(&self) -> String {
        PHONE_ADDRESS.into()
    }
}

/// `Settings`: the profile of the bridge, when there is one, and a way to add more.
pub struct FakeSettings {
    pub saved: bool,
    pub calls: Calls,
}

#[interface(name = "org.freedesktop.NetworkManager.Settings")]
impl FakeSettings {
    fn list_connections(&self) -> Vec<OwnedObjectPath> {
        if self.saved {
            vec![path(BRIDGE_PROFILE)]
        } else {
            vec![]
        }
    }

    fn add_connection(&self, settings: Settings) -> OwnedObjectPath {
        let text = |section: &str, key: &str| {
            settings
                .get(section)
                .and_then(|s| s.get(key))
                .and_then(|v| v.downcast_ref::<&str>().ok())
                .unwrap_or("-")
                .to_owned()
        };
        let line = format!(
            "AddConnection {} {} {}",
            text("connection", "type"),
            text("connection", "id"),
            text("ipv4", "method")
        );
        self.calls.lock().unwrap().push(line);
        path(ADDED)
    }
}

/// The saved profile of the bridge.
pub struct FakeBridgeProfile;

#[interface(name = "org.freedesktop.NetworkManager.Settings.Connection")]
impl FakeBridgeProfile {
    fn get_settings(&self) -> Settings {
        let connection = HashMap::from([
            ("type".to_owned(), owned("bridge")),
            ("id".to_owned(), owned("sysdeck Bluetooth sharing")),
        ]);
        HashMap::from([("connection".to_owned(), connection)])
    }
}

/// Serves the fake NetworkManager on the bus of `bus`, sharing `calls` with the fake BlueZ so
/// that one log tells what happened in what order. `saved` says whether the profile of the
/// bridge exists already. Keep what it returns: the fake goes when it is dropped.
pub async fn serve_nm(
    bus: &sysdeck_testutil::PrivateBus,
    calls: Calls,
    saved: bool,
) -> zbus::Connection {
    let up = Arc::new(AtomicBool::new(false));
    let device = |kind| NmDevice {
        kind,
        state: Mutex::new(100),
        calls: calls.clone(),
        bridge_up: up.clone(),
    };
    let mut builder = bus
        .builder()
        .name(NM)
        .serve_at(
            ROOT,
            Nm {
                bridge_up: up.clone(),
                calls: calls.clone(),
            },
        )
        .serve_at(
            SETTINGS,
            FakeSettings {
                saved,
                calls: calls.clone(),
            },
        )
        .serve_at(BRIDGE_DEVICE, device(13))
        .serve_at(PHONE_DEVICE, device(5))
        .serve_at(PHONE_DEVICE, PhoneDevice);
    if saved {
        builder = builder.serve_at(BRIDGE_PROFILE, FakeBridgeProfile);
    }
    builder
        .build()
        .await
        .expect("serve the fake NetworkManager")
}
