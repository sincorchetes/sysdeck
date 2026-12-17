//! The reading and the signals the indicator of the bar lives on.

use futures_util::StreamExt;

use super::*;
use crate::{
    fake::{Fake, HOME, ROOT, WORK_ACTIVE},
    nm::Command,
};

const ETHERNET_DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const ACCESS_POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";

async fn client(fake: &Fake) -> NetworkManager {
    NetworkManager::new(fake.bus.connect().await)
}

#[tokio::test]
async fn the_status_says_a_vpn_is_up_without_reading_a_profile() {
    let fake = Fake::start().await;
    let status = client(&fake).await.status().await.unwrap();
    assert_eq!(status, Some(Status { up: true }));
}

#[tokio::test]
async fn with_no_vpn_up_the_profiles_say_whether_one_is_saved() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    nm.run(&Command::Disconnect {
        active: WORK_ACTIVE.into(),
    })
    .await
    .unwrap();
    assert_eq!(nm.status().await.unwrap(), Some(Status { up: false }));
}

#[tokio::test]
async fn without_networkmanager_the_status_is_unavailable() {
    let bus = sysdeck_testutil::PrivateBus::start();
    let nm = NetworkManager::new(bus.connect().await);
    assert_eq!(nm.status().await.unwrap_err(), Failure::Unavailable);
}

#[tokio::test]
async fn a_connection_coming_up_is_announced() {
    let fake = Fake::start().await;
    let mut changes = Box::pin(client(&fake).await.status_changes().await.unwrap());
    let outsider = client(&fake).await;
    let home = Command::Connect {
        profile: HOME.into(),
    };
    outsider.run(&home).await.unwrap();
    assert!(changes.next().await.is_some());
}

#[tokio::test]
async fn what_an_access_point_or_a_device_announces_is_not() {
    let fake = Fake::start().await;
    let mut changes = Box::pin(client(&fake).await.status_changes().await.unwrap());
    fake.announce(HOME, ACCESS_POINT).await;
    fake.announce(ROOT, ETHERNET_DEVICE).await;
    fake.announce(WORK_ACTIVE, super::ACTIVE).await;
    let first = changes.next().await.unwrap().unwrap();
    let header = first.header();
    assert_eq!(header.path().unwrap().as_str(), WORK_ACTIVE);
    assert_eq!(header.member().unwrap().as_str(), "PropertiesChanged");
}

/// A NetworkManager with no connection up and no profile saved.
struct Empty;

#[zbus::interface(name = "org.freedesktop.NetworkManager")]
impl Empty {
    #[zbus(property)]
    fn active_connections(&self) -> Vec<zbus::OwnedObjectPath> {
        vec![]
    }
}

struct NoProfiles;

#[zbus::interface(name = "org.freedesktop.NetworkManager.Settings")]
impl NoProfiles {
    fn list_connections(&self) -> Vec<zbus::OwnedObjectPath> {
        vec![]
    }
}

#[tokio::test]
async fn with_no_vpn_up_and_none_saved_there_is_no_status() {
    let bus = sysdeck_testutil::PrivateBus::start();
    let _server = bus
        .builder()
        .name("org.freedesktop.NetworkManager")
        .serve_at(ROOT, Empty)
        .serve_at(crate::fake::SETTINGS, NoProfiles)
        .build()
        .await
        .unwrap();
    let nm = NetworkManager::new(bus.connect().await);
    assert_eq!(nm.status().await.unwrap(), None);
}

#[tokio::test]
async fn the_snapshot_says_whether_the_keyring_is_open() {
    use sysdeck_core::keyring::{NAME, PATH};
    use zbus::interface;

    struct Keyring(bool);

    #[interface(name = "org.sysdeck.Keyring1")]
    impl Keyring {
        fn status(&self) -> (bool, bool) {
            (true, self.0)
        }
    }

    let fake = Fake::start().await;
    let ask = |session: Option<zbus::Connection>| async {
        NetworkManager::new(fake.bus.connect().await)
            .with_session(session)
            .snapshot()
            .await
            .unwrap()
            .keyring_open
    };
    assert!(!ask(None).await);
    let session = fake.bus.connect().await;
    assert!(
        !ask(Some(session.clone())).await,
        "no keyring, and none is started"
    );
    for open in [false, true] {
        let service = fake.bus.connect().await;
        service
            .object_server()
            .at(PATH, Keyring(open))
            .await
            .unwrap();
        service.request_name(NAME).await.unwrap();
        assert_eq!(ask(Some(session.clone())).await, open);
        drop(service);
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
}
