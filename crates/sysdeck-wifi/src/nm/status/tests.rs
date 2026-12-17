//! The reading and the signals the indicator of the bar lives on.

use futures_util::StreamExt;

use super::*;
use crate::{
    fake::{Fake, HOME, WLAN},
    model::LinkState,
    nm::Command,
};

const ACCESS_POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";

async fn client(fake: &Fake) -> NetworkManager {
    NetworkManager::new(fake.bus.connect().await)
}

#[tokio::test]
async fn the_status_has_the_radio_and_the_interface_and_no_networks() {
    let fake = Fake::start().await;
    let status = client(&fake).await.status().await.unwrap();
    assert!(status.enabled && status.hardware_enabled);
    let interface = status.interface.unwrap();
    assert_eq!(interface.path, WLAN);
    assert_eq!(interface.state, LinkState::Connected);
    assert!(status.networks.is_empty());
}

#[tokio::test]
async fn without_networkmanager_the_status_is_unavailable() {
    let bus = sysdeck_testutil::PrivateBus::start();
    let nm = NetworkManager::new(bus.connect().await);
    assert_eq!(nm.status().await.unwrap_err(), Failure::Unavailable);
}

#[tokio::test]
async fn the_radio_being_switched_is_announced() {
    let fake = Fake::start().await;
    let mut changes = Box::pin(client(&fake).await.status_changes().await.unwrap());
    let outsider = client(&fake).await;
    outsider.run(&Command::Radio { on: false }).await.unwrap();
    assert!(changes.next().await.is_some());
}

#[tokio::test]
async fn what_an_access_point_or_a_scan_announces_is_not() {
    let fake = Fake::start().await;
    let mut changes = Box::pin(client(&fake).await.status_changes().await.unwrap());
    fake.announce(HOME, ACCESS_POINT).await;
    fake.announce(WLAN, WIRELESS).await;
    fake.announce(WLAN, DEVICE).await;
    let first = changes.next().await.unwrap().unwrap();
    let header = first.header();
    assert_eq!(header.path().unwrap().as_str(), WLAN);
    assert_eq!(header.member().unwrap().as_str(), "PropertiesChanged");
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
    let nm = |session: Option<zbus::Connection>| async {
        NetworkManager::new(fake.bus.connect().await).with_session(session)
    };
    // No bus of the session to ask: not open.
    assert!(!nm(None).await.snapshot().await.unwrap().keyring_open);
    // A bus with no keyring: not open, and nothing is started.
    let session = fake.bus.connect().await;
    assert!(
        !nm(Some(session.clone()))
            .await
            .snapshot()
            .await
            .unwrap()
            .keyring_open
    );
    // A keyring that is locked, and one that is open.
    for open in [false, true] {
        let service = fake.bus.connect().await;
        service
            .object_server()
            .at(PATH, Keyring(open))
            .await
            .unwrap();
        service.request_name(NAME).await.unwrap();
        let snapshot = nm(Some(session.clone())).await.snapshot().await.unwrap();
        assert_eq!(snapshot.keyring_open, open);
        drop(service);
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
}
