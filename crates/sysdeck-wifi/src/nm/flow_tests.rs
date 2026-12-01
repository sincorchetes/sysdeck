//! The client against a NetworkManager that answers on a private bus.

use super::*;
use crate::{
    fake::{Fake, HOME, WLAN},
    model::{LinkState, Security},
};

async fn client(fake: &Fake) -> NetworkManager {
    NetworkManager::new(fake.bus.connect().await)
}

#[tokio::test]
async fn the_radio_the_wifi_interface_and_the_networks_are_read() {
    let fake = Fake::start().await;
    let snapshot = client(&fake).await.snapshot().await.unwrap();
    assert!(snapshot.enabled && snapshot.hardware_enabled);
    let interface = snapshot.interface.unwrap();
    assert_eq!(
        (interface.path.as_str(), interface.name.as_str()),
        (WLAN, "wlan0")
    );
    assert_eq!(interface.state, LinkState::Connected);
    let names: Vec<_> = snapshot.networks.iter().map(|n| n.ssid.as_str()).collect();
    assert_eq!(names, ["home", "cafe"]);
}

#[tokio::test]
async fn a_network_seen_twice_is_listed_once_by_its_connected_access_point() {
    let fake = Fake::start().await;
    let snapshot = client(&fake).await.snapshot().await.unwrap();
    let home = &snapshot.networks[0];
    assert_eq!((home.path.as_str(), home.strength), (HOME, 80));
    assert!(home.active);
    assert_eq!(home.security, Security::Wpa2);
    assert_eq!(snapshot.networks[1].security, Security::Wep);
}

#[tokio::test]
async fn without_networkmanager_on_the_bus_it_is_reported_as_unavailable() {
    let bus = sysdeck_testutil::PrivateBus::start();
    let nm = NetworkManager::new(bus.connect().await);
    assert_eq!(nm.snapshot().await, Err(Failure::Unavailable));
}

#[tokio::test]
async fn the_radio_is_turned_off_and_on() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    nm.run(&Command::Radio { on: false }).await.unwrap();
    assert!(!nm.snapshot().await.unwrap().enabled);
    nm.run(&Command::Radio { on: true }).await.unwrap();
    assert!(nm.snapshot().await.unwrap().enabled);
    assert_eq!(fake.log(), ["Radio false", "Radio true"]);
}

#[tokio::test]
async fn a_scan_is_requested_with_no_options() {
    let fake = Fake::start().await;
    let scan = Command::Scan {
        interface: WLAN.into(),
    };
    client(&fake).await.run(&scan).await.unwrap();
    assert_eq!(fake.log(), ["RequestScan 0"]);
}

#[tokio::test]
async fn a_scan_that_is_refused_gives_the_reason() {
    let fake = Fake::refusing_scans("Scanning not allowed").await;
    let scan = Command::Scan {
        interface: WLAN.into(),
    };
    let result = client(&fake).await.run(&scan).await;
    assert_eq!(result, Err("Scanning not allowed".to_owned()));
}

#[tokio::test]
async fn the_interface_is_disconnected() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    let disconnect = Command::Disconnect {
        interface: WLAN.into(),
    };
    nm.run(&disconnect).await.unwrap();
    let state = nm.snapshot().await.unwrap().interface.unwrap().state;
    assert_eq!(state, LinkState::Disconnected);
    assert_eq!(fake.log(), ["Disconnect"]);
}

#[tokio::test]
async fn a_path_outside_networkmanager_is_never_called() {
    let fake = Fake::start().await;
    let scan = Command::Scan {
        interface: "/org/bluez/hci0".into(),
    };
    let result = client(&fake).await.run(&scan).await;
    assert!(result.unwrap_err().contains("not a NetworkManager object"));
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn changes_are_announced() {
    use futures_util::StreamExt;
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    let mut changes = nm.changes().await.unwrap();
    let outsider = client(&fake).await;
    outsider.run(&Command::Radio { on: false }).await.unwrap();
    assert!(changes.next().await.is_some());
}
