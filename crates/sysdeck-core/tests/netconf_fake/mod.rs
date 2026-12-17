//! Reading and saving a profile against a NetworkManager on a private bus.
//!
//! Shared by the tests that use it; each one uses only part of it.
#![allow(dead_code)]

use std::{
    net::{Ipv4Addr, Ipv6Addr},
    sync::{Arc, Mutex},
};

#[allow(unused_imports)]
use sysdeck_core::netconf::{
    Cidr, ClientError, ConfigError, EditError, IpConfig, Ipv4Settings, Ipv6Settings, Method,
    Settings, read, save,
};
use sysdeck_testutil::PrivateBus;
use zbus::{Connection, OwnedVariant, Variant, interface};

pub const PROFILE: &str = "/org/freedesktop/NetworkManager/Settings/1";
pub const LOGIN: &str = "/org/freedesktop/NetworkManager/Settings/2";
pub const WIFI: &str = "/org/freedesktop/NetworkManager/Settings/3";
pub const LOCKED: &str = "/org/freedesktop/NetworkManager/Settings/4";
pub const VPN: &str = "/org/freedesktop/NetworkManager/Settings/5";
/// A new VPN that has no secrets and that no agent has any for.
pub const NEW_VPN: &str = "/org/freedesktop/NetworkManager/Settings/6";
/// A VPN that says its password is the profile's own, and that NetworkManager cannot give.
/// A new VPN that NetworkManager fails to read for another reason than having none.
pub const REFUSING_VPN: &str = "/org/freedesktop/NetworkManager/Settings/8";
/// A VPN whose password is for an agent to keep (`password-flags=2`), which has none.
pub const AGENT_VPN: &str = "/org/freedesktop/NetworkManager/Settings/9";
pub const KEEPING_VPN: &str = "/org/freedesktop/NetworkManager/Settings/7";

pub type Stored = Arc<Mutex<Settings>>;

pub fn owned(text: &str) -> OwnedVariant {
    Variant::from(text.to_owned()).try_to_owned().unwrap()
}

pub fn wired() -> Settings {
    Settings::from([
        (
            "connection".to_owned(),
            [("type".to_owned(), owned("802-3-ethernet"))].into(),
        ),
        (
            "ipv4".to_owned(),
            [("method".to_owned(), owned("auto"))].into(),
        ),
    ])
}

pub fn copy(settings: &Settings) -> Settings {
    settings
        .iter()
        .map(|(name, section)| {
            let copy = section
                .iter()
                .map(|(k, v)| (k.clone(), v.try_clone().unwrap()))
                .collect();
            (name.clone(), copy)
        })
        .collect()
}

/// A saved profile. `secrets` is what `GetSecrets` gives, or `None` for a NetworkManager
/// that refuses to give them.
struct FakeProfile {
    pub stored: Stored,
    secrets: Option<Settings>,
    /// Answers `GetSecrets` as NetworkManager does when no agent has anything.
    no_agents: bool,
}

/// What NetworkManager answers when it has no secrets to give.
#[derive(zbus::DBusError, Debug)]
#[zbus(prefix = "org.freedesktop.NetworkManager.AgentManager")]
enum NmError {
    #[zbus(error)]
    ZBus(zbus::Error),
    NoSecrets(String),
}

impl FakeProfile {
    fn plain(stored: Stored) -> Self {
        Self {
            stored,
            secrets: Some(Settings::new()),
            no_agents: false,
        }
    }
}

#[interface(name = "org.freedesktop.NetworkManager.Settings.Connection")]
impl FakeProfile {
    fn get_settings(&self) -> Settings {
        copy(&self.stored.lock().unwrap())
    }

    fn get_secrets(&self, section: String) -> Result<Settings, NmError> {
        if self.no_agents {
            return Err(NmError::NoSecrets(
                "No agents were available for this request.".into(),
            ));
        }
        let secrets = self.secrets.as_ref().ok_or_else(|| {
            NmError::ZBus(zbus::fdo::Error::Failed("secrets refused".into()).into())
        })?;
        Ok(copy(secrets)
            .into_iter()
            .filter(|(name, _)| *name == section)
            .collect())
    }

    fn update(&self, settings: Settings) {
        *self.stored.lock().unwrap() = settings;
    }
}

pub struct Fixture {
    pub bus: PrivateBus,
    pub stored: Stored,
    pub wifi: Stored,
    pub locked: Stored,
    pub vpn: Stored,
    pub new_vpn: Stored,
    pub keeping_vpn: Stored,
    pub refusing_vpn: Stored,
    pub agent_vpn: Stored,
    pub login: Stored,
    _server: Connection,
}

/// A WiFi profile whose password is kept by NetworkManager, apart from the settings.
pub fn wifi() -> Settings {
    let mut settings = wired();
    settings.insert(
        "802-11-wireless-security".into(),
        [("key-mgmt".to_owned(), owned("wpa-psk"))].into(),
    );
    settings
}

pub fn password() -> Settings {
    Settings::from([(
        "802-11-wireless-security".to_owned(),
        [("psk".to_owned(), owned("hunter2hunter2"))].into(),
    )])
}

/// A VPN profile, whose password NetworkManager also keeps apart.
pub fn vpn() -> Settings {
    let mut settings = wired();
    settings.insert(
        "vpn".into(),
        [(
            "service-type".to_owned(),
            owned("org.freedesktop.NetworkManager.openvpn"),
        )]
        .into(),
    );
    settings
}

/// An OpenConnect profile with these options.
pub fn openconnect(data: &[(&str, &str)]) -> Settings {
    let mut settings = vpn();
    let section = settings.get_mut("vpn").unwrap();
    section.insert(
        "service-type".into(),
        owned("org.freedesktop.NetworkManager.openconnect"),
    );
    let data: std::collections::HashMap<String, String> = data
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect();
    section.insert("data".into(), Variant::from(data).try_to_owned().unwrap());
    settings
}

pub fn vpn_secrets() -> Settings {
    Settings::from([(
        "vpn".to_owned(),
        [("secrets".to_owned(), owned("password=hunter2"))].into(),
    )])
}
/// The password of a login, which NetworkManager keeps apart too.
pub fn login_secrets() -> Settings {
    Settings::from([(
        "802-1x".to_owned(),
        [("password".to_owned(), owned("hunter2"))].into(),
    )])
}

pub async fn fixture() -> Fixture {
    let bus = PrivateBus::start();
    let stored: Stored = Arc::new(Mutex::new(wired()));
    let wifi_stored: Stored = Arc::new(Mutex::new(wifi()));
    let locked_stored: Stored = Arc::new(Mutex::new(wifi()));
    let vpn_stored: Stored = Arc::new(Mutex::new(vpn()));
    let new_vpn_stored: Stored = Arc::new(Mutex::new(openconnect(&[])));
    let refusing_vpn_stored: Stored = Arc::new(Mutex::new(openconnect(&[])));
    let agent_vpn_stored: Stored = Arc::new(Mutex::new(openconnect(&[("password-flags", "2")])));
    let keeping_vpn_stored: Stored = Arc::new(Mutex::new(openconnect(&[("password-flags", "0")])));
    let mut login = wired();
    login.insert(
        "802-1x".into(),
        [("identity".to_owned(), owned("ana"))].into(),
    );
    let login_stored: Stored = Arc::new(Mutex::new(login));
    let server = bus
        .builder()
        .name("org.freedesktop.NetworkManager")
        .serve_at(PROFILE, FakeProfile::plain(stored.clone()))
        .serve_at(
            LOGIN,
            FakeProfile {
                stored: login_stored.clone(),
                secrets: Some(login_secrets()),
                no_agents: false,
            },
        )
        .serve_at(
            VPN,
            FakeProfile {
                stored: vpn_stored.clone(),
                secrets: Some(vpn_secrets()),
                no_agents: false,
            },
        )
        .serve_at(
            NEW_VPN,
            FakeProfile {
                stored: new_vpn_stored.clone(),
                secrets: None,
                no_agents: true,
            },
        )
        .serve_at(
            REFUSING_VPN,
            FakeProfile {
                stored: refusing_vpn_stored.clone(),
                secrets: None,
                no_agents: false,
            },
        )
        .serve_at(
            AGENT_VPN,
            FakeProfile {
                stored: agent_vpn_stored.clone(),
                secrets: None,
                no_agents: true,
            },
        )
        .serve_at(
            KEEPING_VPN,
            FakeProfile {
                stored: keeping_vpn_stored.clone(),
                secrets: None,
                no_agents: true,
            },
        )
        .serve_at(
            WIFI,
            FakeProfile {
                stored: wifi_stored.clone(),
                secrets: Some(password()),
                no_agents: false,
            },
        )
        .serve_at(
            LOCKED,
            FakeProfile {
                stored: locked_stored.clone(),
                secrets: None,
                no_agents: false,
            },
        )
        .build()
        .await
        .unwrap();
    Fixture {
        bus,
        stored,
        wifi: wifi_stored,
        locked: locked_stored,
        vpn: vpn_stored,
        new_vpn: new_vpn_stored,
        keeping_vpn: keeping_vpn_stored,
        refusing_vpn: refusing_vpn_stored,
        agent_vpn: agent_vpn_stored,
        login: login_stored,
        _server: server,
    }
}

pub fn manual() -> IpConfig {
    IpConfig {
        v4: Ipv4Settings {
            method: Method::Manual,
            addresses: vec![Cidr {
                address: Ipv4Addr::new(192, 168, 1, 5),
                prefix: 24,
            }],
            gateway: Some(Ipv4Addr::new(192, 168, 1, 1)),
            dns: vec![Ipv4Addr::new(1, 1, 1, 1)],
            ..Ipv4Settings::default()
        },
        v6: Ipv6Settings {
            method: Method::Manual,
            addresses: vec![Cidr {
                address: Ipv6Addr::new(0xfd00, 1, 0, 0, 0, 0, 0, 5),
                prefix: 64,
            }],
            dns: vec![Ipv6Addr::new(0xfd00, 0, 0, 0, 0, 0, 0, 0x53)],
            ..Ipv6Settings::default()
        },
    }
}
