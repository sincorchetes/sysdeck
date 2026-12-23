//! `power-profiles-daemon` and UPower on a private bus, for the tests: three profiles, a
//! machine that is a desktop or a laptop, and a log of what was asked of the daemon.

use std::sync::{Arc, Mutex};

use sysdeck_testutil::PrivateBus;
use zbus::Connection;

use profiles_daemon::FakeDaemon;
use upower::{FakeDevice, FakeUPower};

mod powerd;
mod profiles_daemon;
mod systemd;
mod upower;

pub type Calls = Arc<Mutex<Vec<String>>>;

/// What the fake machine is like.
#[derive(Clone, Default)]
pub struct Machine {
    pub laptop: bool,
    pub on_battery: bool,
    pub degraded: &'static str,
    /// The daemon says no to a change of profile, as polkit would.
    pub refuses: bool,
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
