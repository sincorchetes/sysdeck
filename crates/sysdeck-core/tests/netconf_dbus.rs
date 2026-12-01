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

struct FakeProfile {
    stored: Stored,
}

#[interface(name = "org.freedesktop.NetworkManager.Settings.Connection")]
impl FakeProfile {
    fn get_settings(&self) -> Settings {
        let stored = self.stored.lock().unwrap();
        stored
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

    fn update(&self, settings: Settings) {
        *self.stored.lock().unwrap() = settings;
    }
}

struct Fixture {
    bus: PrivateBus,
    stored: Stored,
    _server: Connection,
}

async fn fixture() -> Fixture {
    let bus = PrivateBus::start();
    let stored: Stored = Arc::new(Mutex::new(wired()));
    let mut login = wired();
    login.insert("802-1x".into(), Default::default());
    let server = bus
        .builder()
        .name("org.freedesktop.NetworkManager")
        .serve_at(
            PROFILE,
            FakeProfile {
                stored: stored.clone(),
            },
        )
        .serve_at(
            LOGIN,
            FakeProfile {
                stored: Arc::new(Mutex::new(login)),
            },
        )
        .build()
        .await
        .unwrap();
    Fixture {
        bus,
        stored,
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
