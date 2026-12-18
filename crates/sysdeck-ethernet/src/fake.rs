//! A NetworkManager that lives on a private bus, for the tests: a connected interface with
//! an address, an unplugged one, a WiFi one (which the panel must leave out), a saved
//! profile for the first and a log of what it was asked to do.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use sysdeck_testutil::PrivateBus;

mod ip;
mod profiles;

use ip::{Ip4Config, Ip6Config};
pub use profiles::{BOND_PROFILE, PROFILE, SLAVE_PROFILE};
use profiles::{FakeProfile, FakeSettings, SETTINGS};
use zbus::{
    Connection, ObjectPath, OwnedObjectPath, OwnedVariant, Variant, interface,
    object_server::SignalEmitter,
};

pub const ROOT: &str = "/org/freedesktop/NetworkManager";
pub const ETH0: &str = "/org/freedesktop/NetworkManager/Devices/1";
pub const ETH1: &str = "/org/freedesktop/NetworkManager/Devices/2";
pub const WLAN: &str = "/org/freedesktop/NetworkManager/Devices/3";
pub const BOND: &str = "/org/freedesktop/NetworkManager/Devices/4";
const IP4: &str = "/org/freedesktop/NetworkManager/IP4Config/1";
const IP6: &str = "/org/freedesktop/NetworkManager/IP6Config/1";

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
        vec![path(WLAN), path(BOND), path(ETH1), path(ETH0)]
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

    #[zbus(property)]
    fn ip6_config(&self) -> OwnedObjectPath {
        path(if self.state == 100 { IP6 } else { "/" })
    }

    async fn disconnect(&mut self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
        self.calls.lock().unwrap().push("Disconnect".into());
        self.state = 30;
        let _ = self.state_changed(&emitter).await;
    }
}

/// The bond `bond0`, which has `eth1` in it.
struct Bond;

#[interface(name = "org.freedesktop.NetworkManager.Device.Bond")]
impl Bond {
    #[zbus(property)]
    fn carrier(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn hw_address(&self) -> String {
        "AA:BB:CC:DD:EE:99".into()
    }

    #[zbus(property)]
    fn slaves(&self) -> Vec<OwnedObjectPath> {
        vec![path(ETH1)]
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

/// The fake, with the bus it lives on and what it was asked.
pub struct Fake {
    pub bus: PrivateBus,
    calls: Calls,
    server: Connection,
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
            .serve_at(IP6, Ip6Config)
            .serve_at(
                SETTINGS,
                FakeSettings {
                    calls: calls.clone(),
                },
            )
            .serve_at(BOND_PROFILE, FakeProfile::bond(calls.clone()))
            .serve_at(SLAVE_PROFILE, FakeProfile::member(calls.clone()))
            .serve_at(BOND, device(10, "bond0", 30))
            .serve_at(BOND, Bond)
            .serve_at(PROFILE, FakeProfile::wired(calls.clone()))
            .build()
            .await
            .expect("serve the fake NetworkManager");
        Self { bus, calls, server }
    }

    /// From now on the profiles that were read once answer with another uuid.
    pub fn reuse_the_paths(&self) {
        self.calls.lock().unwrap().push(profiles::REUSED.into());
    }

    /// What it has been asked, so far.
    pub fn log(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    /// Announces that a property of `interface` changed on the object at `path`, as the real
    /// one does all the time with the strength of an access point.
    pub async fn announce(&self, path: &str, interface: &str) {
        sysdeck_testutil::announce_change(&self.server, path, interface).await;
    }
}
