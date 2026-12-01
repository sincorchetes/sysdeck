//! Reading and saving a profile against a NetworkManager on a private bus.

use std::{
    net::Ipv4Addr,
    sync::{Arc, Mutex},
};

use sysdeck_core::netconf::{
    Cidr, ClientError, ConfigError, EditError, Ipv4Settings, Method, Settings, read, save,
};
use sysdeck_testutil::PrivateBus;
use zbus::{Connection, OwnedVariant, Variant, interface};

const PROFILE: &str = "/org/freedesktop/NetworkManager/Settings/1";
const LOGIN: &str = "/org/freedesktop/NetworkManager/Settings/2";
const WIFI: &str = "/org/freedesktop/NetworkManager/Settings/3";
const LOCKED: &str = "/org/freedesktop/NetworkManager/Settings/4";

type Stored = Arc<Mutex<Settings>>;

fn owned(text: &str) -> OwnedVariant {
    Variant::from(text.to_owned()).try_to_owned().unwrap()
}

fn wired() -> Settings {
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

fn copy(settings: &Settings) -> Settings {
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
    stored: Stored,
    secrets: Option<Settings>,
}

impl FakeProfile {
    fn plain(stored: Stored) -> Self {
        Self {
            stored,
            secrets: Some(Settings::new()),
        }
    }
}

#[interface(name = "org.freedesktop.NetworkManager.Settings.Connection")]
impl FakeProfile {
    fn get_settings(&self) -> Settings {
        copy(&self.stored.lock().unwrap())
    }

    fn get_secrets(&self, section: String) -> zbus::fdo::Result<Settings> {
        let secrets = self
            .secrets
            .as_ref()
            .ok_or_else(|| zbus::fdo::Error::Failed("secrets refused".into()))?;
        Ok(copy(secrets)
            .into_iter()
            .filter(|(name, _)| *name == section)
            .collect())
    }

    fn update(&self, settings: Settings) {
        *self.stored.lock().unwrap() = settings;
    }
}

struct Fixture {
    bus: PrivateBus,
    stored: Stored,
    wifi: Stored,
    locked: Stored,
    _server: Connection,
}

/// A WiFi profile whose password is kept by NetworkManager, apart from the settings.
fn wifi() -> Settings {
    let mut settings = wired();
    settings.insert(
        "802-11-wireless-security".into(),
        [("key-mgmt".to_owned(), owned("wpa-psk"))].into(),
    );
    settings
}

fn password() -> Settings {
    Settings::from([(
        "802-11-wireless-security".to_owned(),
        [("psk".to_owned(), owned("hunter2hunter2"))].into(),
    )])
}

async fn fixture() -> Fixture {
    let bus = PrivateBus::start();
    let stored: Stored = Arc::new(Mutex::new(wired()));
    let wifi_stored: Stored = Arc::new(Mutex::new(wifi()));
    let locked_stored: Stored = Arc::new(Mutex::new(wifi()));
    let mut login = wired();
    login.insert("802-1x".into(), Default::default());
    let server = bus
        .builder()
        .name("org.freedesktop.NetworkManager")
        .serve_at(PROFILE, FakeProfile::plain(stored.clone()))
        .serve_at(LOGIN, FakeProfile::plain(Arc::new(Mutex::new(login))))
        .serve_at(
            WIFI,
            FakeProfile {
                stored: wifi_stored.clone(),
                secrets: Some(password()),
            },
        )
        .serve_at(
            LOCKED,
            FakeProfile {
                stored: locked_stored.clone(),
                secrets: None,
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
        _server: server,
    }
}

fn manual() -> Ipv4Settings {
    Ipv4Settings {
        method: Method::Manual,
        addresses: vec![Cidr {
            address: Ipv4Addr::new(192, 168, 1, 5),
            prefix: 24,
        }],
        gateway: Some(Ipv4Addr::new(192, 168, 1, 1)),
        dns: vec![Ipv4Addr::new(1, 1, 1, 1)],
        ..Ipv4Settings::default()
    }
}

#[tokio::test]
async fn a_profile_is_read() {
    let fixture = fixture().await;
    let connection = fixture.bus.connect().await;
    assert_eq!(
        read(&connection, PROFILE).await,
        Ok(Ipv4Settings::default())
    );
}

#[tokio::test]
async fn saved_settings_are_what_the_profile_reads_back_and_the_rest_stays() {
    let fixture = fixture().await;
    let connection = fixture.bus.connect().await;
    save(&connection, PROFILE, &manual()).await.unwrap();
    assert_eq!(read(&connection, PROFILE).await, Ok(manual()));
    let stored = fixture.stored.lock().unwrap();
    assert!(stored.contains_key("connection"), "the other sections stay");
}

#[tokio::test]
async fn settings_that_are_not_valid_are_refused_before_anything_is_sent() {
    let fixture = fixture().await;
    let connection = fixture.bus.connect().await;
    let bad = Ipv4Settings {
        method: Method::Manual,
        ..Ipv4Settings::default()
    };
    let result = save(&connection, PROFILE, &bad).await;
    assert_eq!(
        result,
        Err(ClientError::Edit(EditError::Invalid(
            ConfigError::NoAddress
        )))
    );
    let stored = fixture.stored.lock().unwrap();
    assert_eq!(stored["ipv4"].len(), 1, "nothing was written");
}

#[tokio::test]
async fn a_profile_that_logs_in_is_refused() {
    let fixture = fixture().await;
    let connection = fixture.bus.connect().await;
    let result = save(&connection, LOGIN, &manual()).await;
    assert_eq!(result, Err(ClientError::Edit(EditError::NeedsLogin)));
}

#[tokio::test]
async fn a_path_outside_the_saved_profiles_is_never_called() {
    let fixture = fixture().await;
    let connection = fixture.bus.connect().await;
    for path in [
        "/org/bluez/hci0",
        "/org/freedesktop/NetworkManager/Devices/1",
        "nope",
    ] {
        assert!(
            matches!(read(&connection, path).await, Err(ClientError::Bus(_))),
            "{path}"
        );
        assert!(matches!(
            save(&connection, path, &manual()).await,
            Err(ClientError::Bus(_))
        ));
    }
}

#[tokio::test]
async fn without_networkmanager_the_error_says_why() {
    let bus = PrivateBus::start();
    let connection = bus.connect().await;
    assert!(matches!(
        read(&connection, PROFILE).await,
        Err(ClientError::Bus(_))
    ));
}

fn secret(stored: &Stored) -> Option<String> {
    let stored = stored.lock().unwrap();
    let psk = stored.get("802-11-wireless-security")?.get("psk")?;
    psk.downcast_ref::<&str>().ok().map(str::to_owned)
}

#[tokio::test]
async fn saving_a_wifi_profile_keeps_its_password() {
    let fixture = fixture().await;
    let connection = fixture.bus.connect().await;
    assert_eq!(
        secret(&fixture.wifi),
        None,
        "the settings carry no password"
    );
    save(&connection, WIFI, &manual()).await.unwrap();
    assert_eq!(secret(&fixture.wifi).as_deref(), Some("hunter2hunter2"));
    let stored = fixture.wifi.lock().unwrap();
    assert!(stored["802-11-wireless-security"].contains_key("key-mgmt"));
    assert!(stored["ipv4"].contains_key("address-data"));
}

#[tokio::test]
async fn a_profile_whose_password_cannot_be_read_is_not_saved() {
    let fixture = fixture().await;
    let connection = fixture.bus.connect().await;
    let result = save(&connection, LOCKED, &manual()).await;
    assert!(matches!(result, Err(ClientError::Bus(_))), "{result:?}");
    assert!(!fixture.locked.lock().unwrap()["ipv4"].contains_key("address-data"));
}

#[tokio::test]
async fn a_profile_without_a_security_section_does_not_ask_for_secrets() {
    let fixture = fixture().await;
    let connection = fixture.bus.connect().await;
    save(&connection, PROFILE, &manual()).await.unwrap();
    assert!(
        !fixture
            .stored
            .lock()
            .unwrap()
            .contains_key("802-11-wireless-security")
    );
}
