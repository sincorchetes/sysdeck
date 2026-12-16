//! The reading and the signals the indicator of the bar lives on.

use futures_util::StreamExt;

use super::*;
use crate::{
    fake::{BOND, ETH0, ETH1, Fake, WLAN},
    model::LinkState,
    nm::Command,
};

const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const WIRED: &str = "org.freedesktop.NetworkManager.Device.Wired";

async fn client(fake: &Fake) -> NetworkManager {
    NetworkManager::new(fake.bus.connect().await)
}

#[tokio::test]
async fn the_status_has_the_wired_interfaces_and_bonds_and_nothing_more() {
    let fake = Fake::start().await;
    let links = client(&fake).await.status().await.unwrap().links;
    let mut paths: Vec<_> = links.iter().map(|l| l.path.as_str()).collect();
    paths.sort_unstable();
    assert_eq!(paths, [ETH0, ETH1, BOND]);
    let eth0 = links.iter().find(|l| l.path == ETH0).unwrap();
    assert_eq!(
        (eth0.name.as_str(), eth0.state),
        ("eth0", LinkState::Connected)
    );
    for link in &links {
        assert!(link.addresses.is_empty() && link.addresses6.is_empty());
        assert!(link.profile.is_none() && link.members.is_empty());
    }
}

#[tokio::test]
async fn without_networkmanager_the_status_is_unavailable() {
    let bus = sysdeck_testutil::PrivateBus::start();
    let nm = NetworkManager::new(bus.connect().await);
    assert_eq!(nm.status().await.unwrap_err(), Failure::Unavailable);
}

#[tokio::test]
async fn a_device_changing_state_is_announced() {
    let fake = Fake::start().await;
    let mut changes = Box::pin(client(&fake).await.status_changes().await.unwrap());
    let outsider = client(&fake).await;
    let disconnect = Command::Disconnect {
        interface: ETH0.into(),
    };
    outsider.run(&disconnect).await.unwrap();
    let first = changes.next().await.unwrap().unwrap();
    assert_eq!(first.header().path().unwrap().as_str(), ETH0);
}

#[tokio::test]
async fn what_an_access_point_or_a_wireless_device_announces_is_not() {
    let fake = Fake::start().await;
    let mut changes = Box::pin(client(&fake).await.status_changes().await.unwrap());
    fake.announce(WLAN, WIRELESS).await;
    fake.announce(ETH0, WIRED).await;
    fake.announce(
        "/org/freedesktop/NetworkManager/AccessPoint/1",
        "x.AccessPoint",
    )
    .await;
    fake.announce(ETH1, DEVICE).await;
    let first = changes.next().await.unwrap().unwrap();
    let header = first.header();
    assert_eq!(header.path().unwrap().as_str(), ETH1);
    assert_eq!(header.member().unwrap().as_str(), "PropertiesChanged");
}
