//! A NetworkManager and a ModemManager that live on a private bus, for the tests: a modem
//! that is connected, one whose SIM wants its PIN, an Ethernet device the panel must leave
//! out, a mobile broadband profile with a password and a PIN of its own, another kind of
//! profile, and a log of what they were asked to do.

use std::sync::{Arc, Mutex};

use sysdeck_testutil::PrivateBus;
use zbus::{
    Connection, ObjectPath, OwnedObjectPath, OwnedVariant, Variant, interface,
    object_server::SignalEmitter,
};

mod ip;
mod modem;
mod profiles;

use modem::{Modem, Sim, ThreeGpp};
pub use profiles::uuid_of;
use profiles::{FakeProfile, FakeSettings, Settings, section, text};

pub const ROOT: &str = "/org/freedesktop/NetworkManager";
pub const MODEM: &str = "/org/freedesktop/NetworkManager/Devices/1";
pub const LOCKED: &str = "/org/freedesktop/NetworkManager/Devices/2";
pub const ETH: &str = "/org/freedesktop/NetworkManager/Devices/3";
const IP4: &str = "/org/freedesktop/NetworkManager/IP4Config/1";
pub const SETTINGS: &str = "/org/freedesktop/NetworkManager/Settings";
pub const OTHER_PROFILE: &str = "/org/freedesktop/NetworkManager/Settings/1";
pub const GSM_PROFILE: &str = "/org/freedesktop/NetworkManager/Settings/2";
/// What `AddConnection` answers with.
pub const ADDED: &str = "/org/freedesktop/NetworkManager/Settings/9";
pub const MM_MODEM0: &str = "/org/freedesktop/ModemManager1/Modem/0";
pub const MM_MODEM1: &str = "/org/freedesktop/ModemManager1/Modem/1";
pub const SIM0: &str = "/org/freedesktop/ModemManager1/SIM/0";
pub const SIM1: &str = "/org/freedesktop/ModemManager1/SIM/1";

/// What the fake was asked to do, in order.
pub type Calls = Arc<Mutex<Vec<String>>>;

fn path(text: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(text).expect("a valid path")
}

struct Manager {
    calls: Calls,
}

#[interface(name = "org.freedesktop.NetworkManager")]
impl Manager {
    fn get_devices(&self) -> Vec<OwnedObjectPath> {
        [ETH, LOCKED, MODEM].iter().map(|p| path(p)).collect()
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
}

struct Device {
    kind: u32,
    name: &'static str,
    udi: &'static str,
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
    fn udi(&self) -> String {
        self.udi.into()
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
        let line = format!("Disconnect {}", self.name);
        self.calls.lock().unwrap().push(line);
        self.state = 30;
        let _ = self.state_changed(&emitter).await;
    }
}

fn gsm_settings() -> Settings {
    Settings::from([
        (
            "connection".to_owned(),
            section(vec![("type", text("gsm")), ("id", text("Orange"))]),
        ),
        (
            "gsm".to_owned(),
            section(vec![
                ("apn", text("orange.es")),
                ("username", text("orange")),
                ("number", text("*98#")),
                ("home-only", owned_bool(true)),
            ]),
        ),
    ])
}

fn owned_bool(value: bool) -> OwnedVariant {
    Variant::from(value).try_to_owned().expect("an owned value")
}

fn gsm_secrets() -> Settings {
    Settings::from([(
        "gsm".to_owned(),
        section(vec![("password", text("oldpass")), ("pin", text("1234"))]),
    )])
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
        let device = |kind, name, udi, state| Device {
            kind,
            name,
            udi,
            state,
            calls: calls.clone(),
        };
        let other = Settings::from([(
            "connection".to_owned(),
            section(vec![("type", text("vpn")), ("id", text("work"))]),
        )]);
        let server = bus
            .builder()
            .name("org.freedesktop.NetworkManager")
            .name("org.freedesktop.ModemManager1")
            .serve_at(
                ROOT,
                Manager {
                    calls: calls.clone(),
                },
            )
            .serve_at(MODEM, device(8, "cdc-wdm0", MM_MODEM0, 100))
            .serve_at(LOCKED, device(8, "cdc-wdm1", MM_MODEM1, 30))
            .serve_at(ETH, device(1, "eth0", "/sys/eth0", 100))
            .serve_at(IP4, ip::Ip4Config)
            .serve_at(
                SETTINGS,
                FakeSettings {
                    calls: calls.clone(),
                },
            )
            .serve_at(
                OTHER_PROFILE,
                FakeProfile::new(other, Settings::new(), calls.clone()),
            )
            .serve_at(
                GSM_PROFILE,
                FakeProfile::new(gsm_settings(), gsm_secrets(), calls.clone()),
            )
            .serve_at(
                ADDED,
                FakeProfile::new(gsm_settings(), Settings::new(), calls.clone()),
            )
            .serve_at(
                MM_MODEM0,
                Modem {
                    model: "EC25",
                    lock: 1,
                    sim: SIM0,
                },
            )
            .serve_at(MM_MODEM0, ThreeGpp)
            .serve_at(
                MM_MODEM1,
                Modem {
                    model: "EG06",
                    lock: 2,
                    sim: SIM1,
                },
            )
            .serve_at(
                SIM0,
                Sim {
                    calls: calls.clone(),
                },
            )
            .serve_at(
                SIM1,
                Sim {
                    calls: calls.clone(),
                },
            )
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
