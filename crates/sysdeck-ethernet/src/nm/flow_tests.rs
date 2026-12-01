//! The client against a NetworkManager that answers on a private bus.

use super::*;
use crate::{
    fake::{ETH0, ETH1, Fake, PROFILE},
    model::LinkState,
};

async fn client(fake: &Fake) -> NetworkManager {
    NetworkManager::new(fake.bus.connect().await)
}

#[tokio::test]
async fn only_the_wired_interfaces_are_listed_connected_ones_first() {
    let fake = Fake::start().await;
    let links = client(&fake).await.snapshot().await.unwrap().links;
    let names: Vec<_> = links.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["eth0", "eth1"], "the WiFi interface is left out");
}

#[tokio::test]
async fn an_interface_is_read_with_its_cable_speed_and_addresses() {
    let fake = Fake::start().await;
    let links = client(&fake).await.snapshot().await.unwrap().links;
    let eth0 = &links[0];
    assert_eq!(eth0.path, ETH0);
    assert_eq!(eth0.state, LinkState::Connected);
    assert!(eth0.carrier);
    assert_eq!(eth0.speed_mbps, Some(1000));
    assert_eq!(eth0.mac, "AA:BB:CC:DD:EE:01");
    assert_eq!(eth0.addresses, ["192.168.1.5/24"]);
    assert_eq!(eth0.gateway.as_deref(), Some("192.168.1.1"));
    assert_eq!(eth0.dns, ["1.1.1.1"]);
    assert_eq!(eth0.addresses6, ["fd00:1::5/64", "fe80::1/64"]);
    assert_eq!(eth0.gateway6.as_deref(), Some("fe80::ffff"));
    assert_eq!(eth0.dns6, ["fd00::53"]);
}

#[tokio::test]
async fn an_unplugged_interface_has_no_cable_no_speed_and_no_address() {
    let fake = Fake::start().await;
    let links = client(&fake).await.snapshot().await.unwrap().links;
    let eth1 = &links[1];
    assert_eq!(eth1.path, ETH1);
    assert!(!eth1.carrier);
    assert_eq!(eth1.speed_mbps, None);
    assert!(eth1.addresses.is_empty());
}

#[tokio::test]
async fn the_saved_profile_belongs_to_its_interface_only() {
    let fake = Fake::start().await;
    let links = client(&fake).await.snapshot().await.unwrap().links;
    assert_eq!(links[0].profile.as_deref(), Some(PROFILE));
    assert_eq!(links[1].profile, None);
}

#[tokio::test]
async fn without_networkmanager_on_the_bus_it_is_reported_as_unavailable() {
    let bus = sysdeck_testutil::PrivateBus::start();
    let nm = NetworkManager::new(bus.connect().await);
    assert_eq!(nm.snapshot().await, Err(Failure::Unavailable));
}

#[tokio::test]
async fn the_interface_is_disconnected() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    nm.run(&Command::Disconnect {
        interface: ETH0.into(),
    })
    .await
    .unwrap();
    let state = nm.snapshot().await.unwrap().links[0].state;
    assert_eq!(state, LinkState::Disconnected);
    assert_eq!(fake.log(), ["Disconnect"]);
}

#[tokio::test]
async fn a_path_outside_networkmanager_is_never_called() {
    let fake = Fake::start().await;
    let disconnect = Command::Disconnect {
        interface: "/org/bluez/hci0".into(),
    };
    let result = client(&fake).await.run(&disconnect).await;
    assert!(result.unwrap_err().contains("not a NetworkManager object"));
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn changes_are_announced() {
    use futures_util::StreamExt;
    let fake = Fake::start().await;
    let mut changes = client(&fake).await.changes().await.unwrap();
    let outsider = client(&fake).await;
    let disconnect = Command::Disconnect {
        interface: ETH0.into(),
    };
    outsider.run(&disconnect).await.unwrap();
    assert!(changes.next().await.is_some());
}
