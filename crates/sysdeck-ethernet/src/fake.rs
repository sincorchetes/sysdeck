//! A NetworkManager that lives on a private bus, for the tests: a connected interface with
//! an address, an unplugged one, a WiFi one (which the panel must leave out), a saved
//! profile for the first and a log of what it was asked to do.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use sysdeck_testutil::PrivateBus;
use zbus::{
    Connection, ObjectPath, OwnedObjectPath, OwnedVariant, Variant, interface,
    object_server::SignalEmitter,
};

pub const ROOT: &str = "/org/freedesktop/NetworkManager";
pub const ETH0: &str = "/org/freedesktop/NetworkManager/Devices/1";
pub const ETH1: &str = "/org/freedesktop/NetworkManager/Devices/2";
pub const WLAN: &str = "/org/freedesktop/NetworkManager/Devices/3";
pub const PROFILE: &str = "/org/freedesktop/NetworkManager/Settings/1";
const SETTINGS: &str = "/org/freedesktop/NetworkManager/Settings";
const IP4: &str = "/org/freedesktop/NetworkManager/IP4Config/1";

/// What the fake was asked to do, in order.
pub type Calls = Arc<Mutex<Vec<String>>>;
type Dicts = Vec<HashMap<String, OwnedVariant>>;

fn path(text: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(text).expect("a valid path")
}

fn owned<'a, T>(value: T) -> OwnedVariant
where
    Variant<'a>: From<T>,
{
    Variant::from(value).try_to_owned().expect("an owned value")
}

fn dict(pairs: Vec<(&str, OwnedVariant)>) -> HashMap<String, OwnedVariant> {
    pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

struct Manager {
    calls: Calls,
}

#[interface(name = "org.freedesktop.NetworkManager")]
impl Manager {
    fn get_devices(&self) -> Vec<OwnedObjectPath> {
        vec![path(WLAN), path(ETH1), path(ETH0)]
    }

    fn activate_connection(
        &self,
        profile: ObjectPath<'_>,
        device: ObjectPath<'_>,
        specific: ObjectPath<'_>,
    ) -> OwnedObjectPath {
        let line = format!("Activate {profile} {device} {specific}");
        self.calls.lock().unwrap().push(line);
        path(IP4)
    }

    fn add_and_activate_connection(
        &self,
        settings: HashMap<String, HashMap<String, OwnedVariant>>,
        device: ObjectPath<'_>,
        _specific: ObjectPath<'_>,
    ) -> (OwnedObjectPath, OwnedObjectPath) {
        let connection = &settings["connection"];
        let text = |key: &str| {
            connection
                .get(key)
                .and_then(|v| v.downcast_ref::<&str>().ok())
                .unwrap_or("-")
                .to_owned()
        };
        let line = format!(
            "Add {} {} {} {device}",
            text("id"),
            text("type"),
            text("interface-name")
        );
        self.calls.lock().unwrap().push(line);
        (path(PROFILE), path(IP4))
    }
}

struct Device {
    kind: u32,
    name: &'static str,
    state: u32,
    calls: Calls,
}

#[interface(name = "org.freedesktop.NetworkManager.Device")]
impl Device {
    #[zbus(property)]
    fn device_type(&self) -> u32 {
        self.kind
    }

    #[zbus(property)]
    fn interface(&self) -> String {
        self.name.into()
    }

    #[zbus(property)]
    fn state(&self) -> u32 {
        self.state
    }

    #[zbus(property)]
    fn ip4_config(&self) -> OwnedObjectPath {
        path(if self.state == 100 { IP4 } else { "/" })
    }

    async fn disconnect(&mut self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
        self.calls.lock().unwrap().push("Disconnect".into());
        self.state = 30;
        let _ = self.state_changed(&emitter).await;
    }
}

struct Wired {
    carrier: bool,
    speed: u32,
}

#[interface(name = "org.freedesktop.NetworkManager.Device.Wired")]
impl Wired {
    #[zbus(property)]
    fn carrier(&self) -> bool {
        self.carrier
    }

    #[zbus(property)]
    fn speed(&self) -> u32 {
        self.speed
    }

    #[zbus(property)]
    fn hw_address(&self) -> String {
        "AA:BB:CC:DD:EE:01".into()
    }
}

struct Ip4Config;

#[interface(name = "org.freedesktop.NetworkManager.IP4Config")]
impl Ip4Config {
    #[zbus(property)]
    fn address_data(&self) -> Dicts {
        vec![dict(vec![
            ("address", owned("192.168.1.5")),
            ("prefix", owned(24_u32)),
        ])]
    }

    #[zbus(property)]
    fn gateway(&self) -> String {
        "192.168.1.1".into()
    }

    #[zbus(property)]
    fn nameserver_data(&self) -> Dicts {
        vec![dict(vec![("address", owned("1.1.1.1"))])]
    }
}

struct FakeSettings;

#[interface(name = "org.freedesktop.NetworkManager.Settings")]
impl FakeSettings {
    fn list_connections(&self) -> Vec<OwnedObjectPath> {
        vec![path(PROFILE)]
    }
}

type Settings = HashMap<String, HashMap<String, OwnedVariant>>;

/// The saved profile of `eth0`. It keeps what it is given, like NetworkManager does.
struct FakeProfile {
    settings: Mutex<Settings>,
    calls: Calls,
}

impl FakeProfile {
    fn new(calls: Calls) -> Self {
        let settings = HashMap::from([(
            "connection".to_owned(),
            dict(vec![
                ("type", owned("802-3-ethernet")),
                ("interface-name", owned("eth0")),
            ]),
        )]);
        Self {
            settings: Mutex::new(settings),
            calls,
        }
    }
}

#[interface(name = "org.freedesktop.NetworkManager.Settings.Connection")]
impl FakeProfile {
    fn get_settings(&self) -> Settings {
        let settings = self.settings.lock().unwrap();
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

    fn update(&self, settings: Settings) {
        self.calls.lock().unwrap().push("Update".into());
        *self.settings.lock().unwrap() = settings;
    }
}

/// The fake, with the bus it lives on and what it was asked.
pub struct Fake {
    pub bus: PrivateBus,
    calls: Calls,
    _server: Connection,
}

impl Fake {
    pub async fn start() -> Self {
        let bus = PrivateBus::start();
        let calls = Calls::default();
        let device = |kind, name, state| Device {
            kind,
            name,
            state,
            calls: calls.clone(),
        };
        let server = bus
            .builder()
            .name("org.freedesktop.NetworkManager")
            .serve_at(
                ROOT,
                Manager {
                    calls: calls.clone(),
                },
            )
            .serve_at(ETH0, device(1, "eth0", 100))
            .serve_at(
                ETH0,
                Wired {
                    carrier: true,
                    speed: 1000,
                },
            )
            .serve_at(ETH1, device(1, "eth1", 20))
            .serve_at(
                ETH1,
                Wired {
                    carrier: false,
                    speed: 0,
                },
            )
            .serve_at(WLAN, device(2, "wlan0", 100))
            .serve_at(IP4, Ip4Config)
            .serve_at(SETTINGS, FakeSettings)
            .serve_at(PROFILE, FakeProfile::new(calls.clone()))
            .build()
            .await
            .expect("serve the fake NetworkManager");
        Self {
            bus,
            calls,
            _server: server,
        }
    }

    /// What it has been asked, so far.
    pub fn log(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}
