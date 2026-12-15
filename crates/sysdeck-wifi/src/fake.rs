//! A NetworkManager that lives on a private bus, for the tests: an Ethernet interface, a
//! WiFi one connected to `home`, three access points (two of them of the same network) and
//! a log of what it was asked to do.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use sysdeck_testutil::PrivateBus;
use zbus::{
    Connection, ObjectPath, OwnedObjectPath, Variant, interface, object_server::SignalEmitter,
};

mod access_point;
mod hotspot;
mod profiles;

use access_point::AccessPoint;
pub use profiles::PROFILE;
use profiles::{FakeProfile, FakeSettings, SETTINGS};

const ACTIVE: &str = "/org/freedesktop/NetworkManager/ActiveConnection/1";
pub const ROOT: &str = "/org/freedesktop/NetworkManager";
pub const ETHERNET: &str = "/org/freedesktop/NetworkManager/Devices/1";
pub const WLAN: &str = "/org/freedesktop/NetworkManager/Devices/2";
pub const HOME: &str = "/org/freedesktop/NetworkManager/AccessPoint/1";
pub const HOME_WEAK: &str = "/org/freedesktop/NetworkManager/AccessPoint/2";
pub const CAFE: &str = "/org/freedesktop/NetworkManager/AccessPoint/3";

/// What the fake was asked to do, in order.
pub type Calls = Arc<Mutex<Vec<String>>>;

#[derive(zbus::DBusError, Debug)]
#[zbus(prefix = "org.freedesktop.NetworkManager")]
pub enum NmError {
    #[zbus(error)]
    ZBus(zbus::Error),
    PermissionDenied(String),
}

fn path(text: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(text).expect("a valid path")
}

struct Manager {
    enabled: bool,
    /// Whether the hotspot of this machine is up.
    sharing: bool,
    calls: Calls,
}

#[interface(name = "org.freedesktop.NetworkManager")]
impl Manager {
    #[zbus(property)]
    fn wireless_enabled(&self) -> bool {
        self.enabled
    }

    #[zbus(property)]
    fn set_wireless_enabled(&mut self, on: bool) {
        self.calls.lock().unwrap().push(format!("Radio {on}"));
        self.enabled = on;
    }

    #[zbus(property)]
    fn wireless_hardware_enabled(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn connectivity(&self) -> u32 {
        3
    }

    #[zbus(property)]
    fn active_connections(&self) -> Vec<OwnedObjectPath> {
        self.sharing.then(|| path(ACTIVE)).into_iter().collect()
    }

    fn check_connectivity(&self) -> u32 {
        self.calls.lock().unwrap().push("CheckConnectivity".into());
        4
    }

    fn get_devices(&self) -> Vec<OwnedObjectPath> {
        vec![path(WLAN), path(ETHERNET)]
    }

    fn activate_connection(
        &self,
        profile: ObjectPath<'_>,
        device: ObjectPath<'_>,
        specific: ObjectPath<'_>,
    ) -> OwnedObjectPath {
        let line = format!("Activate {profile} {device} {specific}");
        self.calls.lock().unwrap().push(line);
        path(ACTIVE)
    }

    fn add_and_activate_connection(
        &self,
        settings: profiles::Settings,
        device: ObjectPath<'_>,
        specific: ObjectPath<'_>,
    ) -> (OwnedObjectPath, OwnedObjectPath) {
        let line = format!("Add {} {device} {specific}", profiles::describe(&settings));
        self.calls.lock().unwrap().push(line);
        (path(PROFILE), path(ACTIVE))
    }
}

/// Where secret agents are told about, which logs the agent that registers.
struct AgentManager {
    calls: Calls,
}

#[interface(name = "org.freedesktop.NetworkManager.AgentManager")]
impl AgentManager {
    fn register_with_capabilities(&self, identifier: String, capabilities: u32) {
        let line = format!("RegisterAgent {identifier} {capabilities}");
        self.calls.lock().unwrap().push(line);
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

    async fn disconnect(&mut self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
        self.calls.lock().unwrap().push("Disconnect".into());
        self.state = 30;
        let _ = self.state_changed(&emitter).await;
    }
}

struct Wireless {
    refuses: Option<&'static str>,
    calls: Calls,
}

#[interface(name = "org.freedesktop.NetworkManager.Device.Wireless")]
impl Wireless {
    #[zbus(property)]
    fn access_points(&self) -> Vec<OwnedObjectPath> {
        vec![path(HOME), path(HOME_WEAK), path(CAFE)]
    }

    #[zbus(property)]
    fn active_access_point(&self) -> OwnedObjectPath {
        path(HOME)
    }

    fn request_scan(
        &self,
        options: std::collections::HashMap<String, Variant<'_>>,
    ) -> Result<(), NmError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("RequestScan {}", options.len()));
        match self.refuses {
            Some(reason) => Err(NmError::PermissionDenied(reason.into())),
            None => Ok(()),
        }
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
        Self::build(None, false).await
    }

    /// A NetworkManager that refuses to scan, for what the user sees when it does.
    pub async fn refusing_scans(reason: &'static str) -> Self {
        Self::build(Some(reason), false).await
    }

    /// A NetworkManager whose machine is sharing its connection through a hotspot.
    pub async fn sharing() -> Self {
        Self::build(None, true).await
    }

    async fn build(refuses: Option<&'static str>, sharing: bool) -> Self {
        let bus = PrivateBus::start();
        let calls = Calls::default();
        let device = |kind, name, state| Device {
            kind,
            name,
            state,
            calls: calls.clone(),
        };
        let access_point = |ssid, strength, rsn| AccessPoint {
            ssid,
            strength,
            rsn,
        };
        let server = bus
            .builder()
            .name("org.freedesktop.NetworkManager")
            .serve_at(
                ROOT,
                Manager {
                    enabled: true,
                    sharing,
                    calls: calls.clone(),
                },
            )
            .serve_at(ETHERNET, device(1, "eth0", 100))
            .serve_at(WLAN, device(2, "wlan0", 100))
            .serve_at(
                WLAN,
                Wireless {
                    refuses,
                    calls: calls.clone(),
                },
            )
            .serve_at(
                "/org/freedesktop/NetworkManager/AgentManager",
                AgentManager {
                    calls: calls.clone(),
                },
            )
            .serve_at(SETTINGS, FakeSettings)
            .serve_at(PROFILE, FakeProfile::new(calls.clone()))
            .serve_at(HOME, access_point(b"home", 80, 0x100))
            .serve_at(HOME_WEAK, access_point(b"home", 30, 0x100))
            .serve_at(CAFE, access_point(b"cafe", 55, 0))
            .serve_at(ACTIVE, hotspot::HotspotConnection)
            .build()
            .await
            .expect("serve the fake NetworkManager");
        Self { bus, calls, server }
    }

    /// Announces that a property of `interface` changed on the object at `path`, as the real
    /// one does all the time with the strength of an access point.
    pub async fn announce(&self, path: &str, interface: &str) {
        let changed: HashMap<&str, Variant<'_>> = HashMap::new();
        let body = (interface, changed, Vec::<&str>::new());
        self.server
            .emit_signal(
                None::<&str>,
                path,
                "org.freedesktop.DBus.Properties",
                "PropertiesChanged",
                &body,
            )
            .await
            .expect("announce a change");
    }

    /// What it has been asked, so far.
    pub fn log(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}
