//! A NetworkManager that lives on a private bus, for the tests: a bridge `br0` with `eth1`
//! in it (and its profiles), a VLAN `eth0.10` on `eth0`, a free wired interface, a bridge
//! that is saved but not active, a wired profile that has nothing to do with it, and a log
//! of what it was asked to do.

use std::sync::{Arc, Mutex};

use sysdeck_testutil::PrivateBus;
use zbus::{Connection, ObjectPath, OwnedObjectPath, interface, object_server::SignalEmitter};

mod devices;
mod ip;
mod profiles;

use devices::{Bridge, IpTunnel, PppConnection, Vlan, Vxlan};
use ip::Ip4Config;
use profiles::{FakeProfile, FakeSettings, Settings, number, settings, text};

pub const ROOT: &str = "/org/freedesktop/NetworkManager";
pub const ETH0: &str = "/org/freedesktop/NetworkManager/Devices/1";
pub const ETH1: &str = "/org/freedesktop/NetworkManager/Devices/2";
pub const BR0: &str = "/org/freedesktop/NetworkManager/Devices/3";
pub const VLAN10: &str = "/org/freedesktop/NetworkManager/Devices/4";
pub const WLAN: &str = "/org/freedesktop/NetworkManager/Devices/5";
pub const PPP0: &str = "/org/freedesktop/NetworkManager/Devices/6";
pub const GRE1: &str = "/org/freedesktop/NetworkManager/Devices/7";
pub const VX10: &str = "/org/freedesktop/NetworkManager/Devices/8";
const PPP_ACTIVE: &str = "/org/freedesktop/NetworkManager/ActiveConnection/1";
const IP4: &str = "/org/freedesktop/NetworkManager/IP4Config/1";
pub const SETTINGS: &str = "/org/freedesktop/NetworkManager/Settings";
pub const ETHERNET_PROFILE: &str = "/org/freedesktop/NetworkManager/Settings/1";
pub const BRIDGE_PROFILE: &str = "/org/freedesktop/NetworkManager/Settings/2";
pub const VLAN_PROFILE: &str = "/org/freedesktop/NetworkManager/Settings/3";
pub const MEMBER_PROFILE: &str = "/org/freedesktop/NetworkManager/Settings/4";
pub const SAVED_PROFILE: &str = "/org/freedesktop/NetworkManager/Settings/5";
pub const MEMBER9_PROFILE: &str = "/org/freedesktop/NetworkManager/Settings/6";
pub const PPPOE_PROFILE: &str = "/org/freedesktop/NetworkManager/Settings/7";
pub const GRE_PROFILE: &str = "/org/freedesktop/NetworkManager/Settings/10";
pub const VXLAN_PROFILE: &str = "/org/freedesktop/NetworkManager/Settings/11";
/// What `AddConnection` answers with.
pub const ADDED: &str = "/org/freedesktop/NetworkManager/Settings/9";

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
        [GRE1, VX10, PPP0, WLAN, VLAN10, BR0, ETH1, ETH0]
            .iter()
            .map(|p| path(p))
            .collect()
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
        path(if matches!(self.name, "br0" | "ppp0") {
            IP4
        } else {
            "/"
        })
    }

    #[zbus(property)]
    fn ip6_config(&self) -> OwnedObjectPath {
        path("/")
    }

    #[zbus(property)]
    fn active_connection(&self) -> OwnedObjectPath {
        path(if self.name == "ppp0" { PPP_ACTIVE } else { "/" })
    }

    async fn disconnect(&mut self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
        let line = format!("Disconnect {}", self.name);
        self.calls.lock().unwrap().push(line);
        self.state = 30;
        let _ = self.state_changed(&emitter).await;
    }
}

fn connection(kind: &str, id: &str, interface: &str) -> Vec<(&'static str, zbus::OwnedVariant)> {
    vec![
        ("type", text(kind)),
        ("id", text(id)),
        ("interface-name", text(interface)),
    ]
}

fn member(master: &str, interface: &str) -> Settings {
    let mut section = connection("802-3-ethernet", &format!("slave of {master}"), interface);
    section.push(("master", text(master)));
    section.push(("slave-type", text("bridge")));
    settings(vec![("connection", section)])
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
        let profile = |s: Settings| FakeProfile::new(s, calls.clone());
        let tunnel =
            |kind: &str, name: &str, section: &str, extra: Vec<(&str, zbus::OwnedVariant)>| {
                let mut s = settings(vec![(
                    "connection",
                    vec![
                        ("type", text(kind)),
                        ("id", text(name)),
                        ("interface-name", text(name)),
                    ],
                )]);
                let mut values = vec![("local", text("10.0.0.1")), ("remote", text("10.0.0.2"))];
                values.extend(extra);
                s.insert(
                    section.into(),
                    values.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
                );
                s
            };
        let gre = tunnel("ip-tunnel", "gre1", "ip-tunnel", vec![("mode", number(2))]);
        let vxlan = tunnel("vxlan", "vx10", "vxlan", vec![("id", number(10))]);
        let pppoe = {
            let mut s = settings(vec![(
                "connection",
                vec![("type", text("pppoe")), ("id", text("Movistar"))],
            )]);
            s.insert(
                "pppoe".into(),
                [
                    ("parent".to_owned(), text("eth0")),
                    ("username".to_owned(), text("ana@isp")),
                ]
                .into(),
            );
            s
        };
        let vlan = {
            let mut s = settings(vec![(
                "connection",
                connection("vlan", "eth0.10", "eth0.10"),
            )]);
            s.insert(
                "vlan".into(),
                [
                    ("parent".to_owned(), text("eth0")),
                    ("id".to_owned(), number(10)),
                ]
                .into(),
            );
            s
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
            .serve_at(ETH0, device(1, "eth0", 30))
            .serve_at(ETH1, device(1, "eth1", 100))
            .serve_at(BR0, device(13, "br0", 100))
            .serve_at(BR0, Bridge)
            .serve_at(VLAN10, device(11, "eth0.10", 30))
            .serve_at(VLAN10, Vlan)
            .serve_at(WLAN, device(2, "wlan0", 100))
            .serve_at(PPP0, device(23, "ppp0", 100))
            .serve_at(GRE1, device(17, "gre1", 30))
            .serve_at(GRE1, IpTunnel)
            .serve_at(VX10, device(19, "vx10", 30))
            .serve_at(VX10, Vxlan)
            .serve_at(GRE_PROFILE, profile(gre))
            .serve_at(VXLAN_PROFILE, profile(vxlan))
            .serve_at(PPP_ACTIVE, PppConnection)
            .serve_at(IP4, Ip4Config)
            .serve_at(
                SETTINGS,
                FakeSettings {
                    calls: calls.clone(),
                },
            )
            .serve_at(
                ETHERNET_PROFILE,
                profile(settings(vec![(
                    "connection",
                    connection("802-3-ethernet", "lan", "eth0"),
                )])),
            )
            .serve_at(
                BRIDGE_PROFILE,
                profile(settings(vec![(
                    "connection",
                    connection("bridge", "br0", "br0"),
                )])),
            )
            .serve_at(VLAN_PROFILE, profile(vlan))
            .serve_at(MEMBER_PROFILE, profile(member("br0", "eth1")))
            .serve_at(
                SAVED_PROFILE,
                profile(settings(vec![(
                    "connection",
                    connection("bridge", "br9", "br9"),
                )])),
            )
            .serve_at(MEMBER9_PROFILE, profile(member("br9", "eth5")))
            .serve_at(PPPOE_PROFILE, profile(pppoe))
            .serve_at(
                ADDED,
                profile(settings(vec![(
                    "connection",
                    connection("bridge", "added", "added"),
                )])),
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

    /// From now on the profiles that were read once answer with another uuid.
    pub fn reuse_the_paths(&self) {
        self.calls.lock().unwrap().push(profiles::REUSED.into());
    }

    /// What it has been asked, so far.
    pub fn log(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}
