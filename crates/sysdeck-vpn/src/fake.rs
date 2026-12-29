//! A NetworkManager that lives on a private bus, for the tests: an OpenVPN that is
//! connected (with a password kept apart), a WireGuard that is not, an Ethernet profile
//! that has nothing to do with VPNs, and a log of what it was asked to do.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use sysdeck_testutil::PrivateBus;
use zbus::{Connection, ObjectPath, OwnedObjectPath, OwnedVariant, Variant, interface};

pub const ROOT: &str = "/org/freedesktop/NetworkManager";
pub const SETTINGS: &str = "/org/freedesktop/NetworkManager/Settings";
const AGENTS: &str = "/org/freedesktop/NetworkManager/AgentManager";
pub const WORK: &str = "/org/freedesktop/NetworkManager/Settings/1";
pub const HOME: &str = "/org/freedesktop/NetworkManager/Settings/2";
pub const ETHERNET: &str = "/org/freedesktop/NetworkManager/Settings/3";
pub const WORK_ACTIVE: &str = "/org/freedesktop/NetworkManager/ActiveConnection/1";
pub const LAN_ACTIVE: &str = "/org/freedesktop/NetworkManager/ActiveConnection/2";
pub const HOME_ACTIVE: &str = "/org/freedesktop/NetworkManager/ActiveConnection/3";
/// The IPv4 configuration of the work VPN: an address inside its network.
const WORK_IP4: &str = "/org/freedesktop/NetworkManager/IP4Config/1";
/// What `AddConnection` answers with.
pub const ADDED: &str = "/org/freedesktop/NetworkManager/Settings/9";

/// What the fake was asked to do, in order.
pub type Calls = Arc<Mutex<Vec<String>>>;

mod profiles;

pub use profiles::uuid_of;
use profiles::{FakeProfile, FakeSettings, Settings};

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
    /// The connections that are up, which a call changes.
    up: Mutex<Vec<&'static str>>,
    calls: Calls,
}

#[interface(name = "org.freedesktop.NetworkManager")]
impl Manager {
    #[zbus(property)]
    fn active_connections(&self) -> Vec<OwnedObjectPath> {
        self.up.lock().unwrap().iter().map(|p| path(p)).collect()
    }

    /// Brings up a profile: its connection is the one that is of it, if the fake has one.
    async fn activate_connection(
        &self,
        profile: ObjectPath<'_>,
        device: ObjectPath<'_>,
        specific: ObjectPath<'_>,
        #[zbus(signal_emitter)] emitter: zbus::object_server::SignalEmitter<'_>,
    ) -> OwnedObjectPath {
        let line = format!("Activate {profile} {device} {specific}");
        self.calls.lock().unwrap().push(line);
        let connection = if profile.as_str() == HOME {
            HOME_ACTIVE
        } else {
            WORK_ACTIVE
        };
        {
            let mut up = self.up.lock().unwrap();
            if !up.contains(&connection) {
                up.push(connection);
            }
        }
        let _ = self.active_connections_changed(&emitter).await;
        path(connection)
    }

    async fn deactivate_connection(
        &self,
        active: ObjectPath<'_>,
        #[zbus(signal_emitter)] emitter: zbus::object_server::SignalEmitter<'_>,
    ) {
        self.calls
            .lock()
            .unwrap()
            .push(format!("Deactivate {active}"));
        self.up.lock().unwrap().retain(|p| *p != active.as_str());
        let _ = self.active_connections_changed(&emitter).await;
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

/// A connection that is up: of which profile, of what type and in which state.
struct Active {
    kind: &'static str,
    state: u32,
    profile: &'static str,
    /// Where its IPv4 configuration is; `/` when it has none, as NetworkManager says.
    ip4: &'static str,
}

/// What a VPN got inside its network: a private address, and a link-local one that must
/// not be shown.
struct Ip4Config;

#[interface(name = "org.freedesktop.NetworkManager.IP4Config")]
impl Ip4Config {
    #[zbus(property)]
    fn address_data(&self) -> Vec<HashMap<String, OwnedVariant>> {
        vec![
            dict(vec![
                ("address", owned("10.8.0.2")),
                ("prefix", owned(24_u32)),
            ]),
            dict(vec![
                ("address", owned("fe80::1")),
                ("prefix", owned(64_u32)),
            ]),
        ]
    }
}

#[interface(name = "org.freedesktop.NetworkManager.Connection.Active")]
impl Active {
    #[zbus(property, name = "Type")]
    fn kind(&self) -> String {
        self.kind.into()
    }

    #[zbus(property)]
    fn state(&self) -> u32 {
        self.state
    }

    #[zbus(property)]
    fn connection(&self) -> OwnedObjectPath {
        path(self.profile)
    }

    #[zbus(property)]
    fn ip4_config(&self) -> OwnedObjectPath {
        path(self.ip4)
    }
}

/// The fake, with the bus it lives on and what it was asked.
pub struct Fake {
    pub bus: PrivateBus,
    calls: Calls,
    /// Holds the name of NetworkManager: it calls the agents.
    pub server: Connection,
}

impl Fake {
    pub async fn start() -> Self {
        let bus = PrivateBus::start();
        let calls = Calls::default();
        let work = FakeProfile::new(
            vec![
                (
                    "connection",
                    vec![("type", owned("vpn")), ("id", owned("work"))],
                ),
                (
                    "vpn",
                    vec![
                        (
                            "service-type",
                            owned("org.freedesktop.NetworkManager.openvpn"),
                        ),
                        ("user-name", owned("ana")),
                        (
                            "data",
                            owned(HashMap::from([
                                ("remote".to_owned(), "vpn.example.org".to_owned()),
                                ("ca".to_owned(), "/etc/ca.pem".to_owned()),
                            ])),
                        ),
                    ],
                ),
            ],
            Settings::from([(
                "vpn".to_owned(),
                dict(vec![("secrets", owned("password=hunter2"))]),
            )]),
            calls.clone(),
        );
        let home = FakeProfile::new(
            vec![(
                "connection",
                vec![("type", owned("wireguard")), ("id", owned("home"))],
            )],
            Settings::new(),
            calls.clone(),
        );
        let lan = FakeProfile::new(
            vec![(
                "connection",
                vec![("type", owned("802-3-ethernet")), ("id", owned("lan"))],
            )],
            Settings::new(),
            calls.clone(),
        );
        let server = bus
            .builder()
            .name("org.freedesktop.NetworkManager")
            .serve_at(
                ROOT,
                Manager {
                    up: Mutex::new(vec![LAN_ACTIVE, WORK_ACTIVE]),
                    calls: calls.clone(),
                },
            )
            .serve_at(
                AGENTS,
                AgentManager {
                    calls: calls.clone(),
                },
            )
            .serve_at(
                SETTINGS,
                FakeSettings {
                    calls: calls.clone(),
                },
            )
            .serve_at(WORK_IP4, Ip4Config)
            .serve_at(WORK, work)
            .serve_at(HOME, home)
            .serve_at(ETHERNET, lan)
            .serve_at(
                WORK_ACTIVE,
                Active {
                    kind: "vpn",
                    state: 2,
                    profile: WORK,
                    ip4: WORK_IP4,
                },
            )
            .serve_at(
                LAN_ACTIVE,
                Active {
                    kind: "802-3-ethernet",
                    state: 2,
                    profile: ETHERNET,
                    ip4: "/",
                },
            )
            .serve_at(
                HOME_ACTIVE,
                Active {
                    kind: "wireguard",
                    state: 2,
                    profile: HOME,
                    ip4: "/",
                },
            )
            .build()
            .await
            .expect("serve the fake NetworkManager");
        Self { bus, calls, server }
    }

    /// Announces that a property of `interface` changed on the object at `path`.
    pub async fn announce(&self, path: &str, interface: &str) {
        sysdeck_testutil::announce_change(&self.server, path, interface).await;
    }

    /// What it has been asked, so far.
    pub fn log(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}
