//! `power-profiles-daemon` and UPower on a private bus, for the tests: three profiles, a
//! machine that is a desktop or a laptop, and a log of what was asked of the daemon.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use sysdeck_testutil::PrivateBus;
use zbus::{Connection, OwnedVariant, Variant, fdo, interface};

pub type Calls = Arc<Mutex<Vec<String>>>;

fn var<'a, T: Into<Variant<'a>>>(value: T) -> OwnedVariant {
    OwnedVariant::try_from(value.into()).unwrap()
}

/// What the fake machine is like.
#[derive(Clone, Default)]
pub struct Machine {
    pub laptop: bool,
    pub on_battery: bool,
    pub degraded: &'static str,
    /// The daemon says no to a change of profile, as polkit would.
    pub refuses: bool,
}

struct FakeDaemon {
    active: String,
    machine: Machine,
    calls: Calls,
}

#[interface(name = "org.freedesktop.UPower.PowerProfiles")]
impl FakeDaemon {
    #[zbus(property)]
    fn active_profile(&self) -> String {
        self.active.clone()
    }

    #[zbus(property)]
    fn set_active_profile(&mut self, name: String) -> zbus::Result<()> {
        self.calls.lock().unwrap().push(format!("Set {name}"));
        if self.machine.refuses {
            return Err(fdo::Error::AccessDenied("not allowed".into()).into());
        }
        self.active = name;
        Ok(())
    }

    #[zbus(property)]
    fn profiles(&self) -> Vec<HashMap<String, OwnedVariant>> {
        ["power-saver", "balanced", "performance"]
            .iter()
            .map(|name| {
                HashMap::from([
                    ("Profile".to_owned(), var(*name)),
                    ("Driver".to_owned(), var("amd_pstate")),
                ])
            })
            .collect()
    }

    #[zbus(property)]
    fn performance_degraded(&self) -> String {
        self.machine.degraded.into()
    }

    #[zbus(property)]
    fn active_profile_holds(&self) -> Vec<HashMap<String, OwnedVariant>> {
        vec![HashMap::from([
            ("Profile".to_owned(), var("performance")),
            ("ApplicationId".to_owned(), var("org.game.Play")),
            ("Reason".to_owned(), var("Playing")),
        ])]
    }

    #[zbus(property)]
    fn battery_aware(&self) -> bool {
        true
    }
}

struct FakeUPower {
    machine: Machine,
}

#[interface(name = "org.freedesktop.UPower")]
impl FakeUPower {
    #[zbus(property)]
    fn on_battery(&self) -> bool {
        self.machine.on_battery
    }

    #[zbus(property)]
    fn lid_is_present(&self) -> bool {
        self.machine.laptop
    }

    fn enumerate_devices(&self) -> Vec<zbus::OwnedObjectPath> {
        let mut paths = vec!["/org/freedesktop/UPower/devices/line_power_AC".to_owned()];
        if self.machine.laptop {
            paths.push("/org/freedesktop/UPower/devices/battery_BAT0".into());
        }
        paths.push("/org/outside/the/tree".into());
        paths
            .into_iter()
            .map(|p| zbus::OwnedObjectPath::try_from(p).unwrap())
            .collect()
    }
}

struct FakeDevice {
    kind: u32,
}

#[interface(name = "org.freedesktop.UPower.Device")]
impl FakeDevice {
    #[zbus(property, name = "Type")]
    fn kind(&self) -> u32 {
        self.kind
    }

    #[zbus(property)]
    fn is_present(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn state(&self) -> u32 {
        2
    }

    #[zbus(property)]
    fn percentage(&self) -> f64 {
        67.0
    }

    #[zbus(property)]
    fn time_to_empty(&self) -> i64 {
        7800
    }

    #[zbus(property)]
    fn time_to_full(&self) -> i64 {
        0
    }

    #[zbus(property)]
    fn energy_rate(&self) -> f64 {
        8.2
    }

    #[zbus(property)]
    fn capacity(&self) -> f64 {
        91.0
    }

    #[zbus(property)]
    fn model(&self) -> String {
        "BAT0".into()
    }
}

/// The fake on its own bus, until dropped.
pub struct Fake {
    pub bus: PrivateBus,
    pub calls: Calls,
    _server: Connection,
}

impl Fake {
    pub async fn start(machine: Machine) -> Self {
        let bus = PrivateBus::start();
        let calls = Calls::default();
        let server = bus
            .builder()
            .name("org.freedesktop.UPower.PowerProfiles")
            .serve_at(
                "/org/freedesktop/UPower/PowerProfiles",
                FakeDaemon {
                    active: "balanced".into(),
                    machine: machine.clone(),
                    calls: calls.clone(),
                },
            )
            .build()
            .await
            .unwrap();
        // UPower is a second name on the same connection, as far as the clients can tell.
        server.request_name("org.freedesktop.UPower").await.unwrap();
        let objects = server.object_server();
        objects
            .at(
                "/org/freedesktop/UPower",
                FakeUPower {
                    machine: machine.clone(),
                },
            )
            .await
            .unwrap();
        objects
            .at(
                "/org/freedesktop/UPower/devices/line_power_AC",
                FakeDevice { kind: 1 },
            )
            .await
            .unwrap();
        objects
            .at(
                "/org/freedesktop/UPower/devices/battery_BAT0",
                FakeDevice { kind: 2 },
            )
            .await
            .unwrap();
        Self {
            bus,
            calls,
            _server: server,
        }
    }

    /// A client of the fake.
    pub async fn client(&self) -> Connection {
        self.bus.connect().await
    }

    /// Says, as UPower, that something at `path` changed.
    pub async fn announce(&self, path: &str) {
        let nothing = std::collections::HashMap::<String, zbus::Variant<'_>>::new();
        self._server
            .emit_signal(
                None::<&str>,
                path,
                "org.freedesktop.DBus.Properties",
                "PropertiesChanged",
                &("org.freedesktop.UPower", nothing, Vec::<String>::new()),
            )
            .await
            .unwrap();
    }
}

/// `sysdeck-powerd` as the panel sees it: it writes down the profile it is asked to apply.
struct FakeSysdeckPower {
    calls: Calls,
}

#[interface(name = "org.sysdeck.Power1")]
impl FakeSysdeckPower {
    fn apply_profile(&self, profile: String, interactive: bool) {
        self.calls
            .lock()
            .unwrap()
            .push(format!("Apply {profile} {interactive}"));
    }
}

impl Fake {
    /// Puts `sysdeck-powerd` on the bus too.
    pub async fn with_sysdeck_power(machine: Machine) -> Self {
        let fake = Self::start(machine).await;
        fake._server
            .request_name("org.sysdeck.Power1")
            .await
            .unwrap();
        fake._server
            .object_server()
            .at(
                "/org/sysdeck/Power1",
                FakeSysdeckPower {
                    calls: fake.calls.clone(),
                },
            )
            .await
            .unwrap();
        fake
    }
}

/// systemd as the panel sees it: it knows which unit runs process 1491, and writes down what it
/// is asked to restart or stop.
struct FakeManager {
    calls: Calls,
}

#[interface(name = "org.freedesktop.systemd1.Manager")]
impl FakeManager {
    #[zbus(name = "GetUnitByPID")]
    fn get_unit_by_pid(&self, pid: u32) -> fdo::Result<zbus::OwnedObjectPath> {
        if pid == 1491 {
            Ok(
                zbus::OwnedObjectPath::try_from("/org/freedesktop/systemd1/unit/scx_2eservice")
                    .unwrap(),
            )
        } else {
            Err(fdo::Error::Failed("no unit".into()))
        }
    }

    fn restart_unit(&self, name: String, _mode: String) -> zbus::OwnedObjectPath {
        self.calls
            .lock()
            .unwrap()
            .push(format!("RestartUnit {name}"));
        zbus::OwnedObjectPath::try_from("/org/freedesktop/systemd1/job/1").unwrap()
    }

    fn stop_unit(&self, name: String, _mode: String) -> zbus::OwnedObjectPath {
        self.calls.lock().unwrap().push(format!("StopUnit {name}"));
        zbus::OwnedObjectPath::try_from("/org/freedesktop/systemd1/job/2").unwrap()
    }
}

struct FakeUnit;

#[interface(name = "org.freedesktop.systemd1.Unit")]
impl FakeUnit {
    #[zbus(property)]
    fn id(&self) -> String {
        "scx.service".into()
    }
}

impl Fake {
    /// Puts systemd on the bus too.
    pub async fn with_systemd(machine: Machine) -> Self {
        let fake = Self::start(machine).await;
        fake._server
            .request_name("org.freedesktop.systemd1")
            .await
            .unwrap();
        let objects = fake._server.object_server();
        objects
            .at(
                "/org/freedesktop/systemd1",
                FakeManager {
                    calls: fake.calls.clone(),
                },
            )
            .await
            .unwrap();
        objects
            .at("/org/freedesktop/systemd1/unit/scx_2eservice", FakeUnit)
            .await
            .unwrap();
        fake
    }
}
