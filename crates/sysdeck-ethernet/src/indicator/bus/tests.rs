//! What the indicator does, against a NetworkManager on a private bus.

use std::time::Duration;

use super::*;
use crate::fake::{ETH0, ETH1, Fake};

async fn client(fake: &Fake) -> NetworkManager {
    NetworkManager::new(fake.bus.connect().await)
}

async fn pin_of(nm: &NetworkManager, name: &str) -> Pin {
    let view = read_on(nm).await.unwrap();
    view.wires.into_iter().find(|w| w.name == name).unwrap().pin
}

#[tokio::test]
async fn the_menu_reads_the_addresses_and_the_icon_does_not() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    let view = read_on(&nm).await.unwrap();
    assert!(view.wires.iter().any(|w| w.address.is_some()));
    assert_eq!(status_on(&nm).await, Some(Status { connected: true }));
}

#[tokio::test]
async fn without_networkmanager_there_is_nothing_to_read() {
    let bus = sysdeck_testutil::PrivateBus::start();
    let nm = NetworkManager::new(bus.connect().await);
    assert_eq!(read_on(&nm).await, None);
    assert_eq!(status_on(&nm).await, None);
    let pin = Pin {
        path: ETH0.into(),
        name: "eth0".into(),
        profile: None,
        connected: true,
    };
    assert_eq!(toggle_on(&nm, &pin).await, Toggled::Failed);
}

#[tokio::test]
async fn a_connected_wire_is_taken_down_and_the_icon_follows() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    let pin = pin_of(&nm, "eth0").await;
    assert_eq!(toggle_on(&nm, &pin).await, Toggled::Done);
    assert_eq!(fake.log(), ["Disconnect"]);
    assert_eq!(status_on(&nm).await, Some(Status { connected: false }));
}

#[tokio::test]
async fn a_wire_that_changed_since_it_was_shown_is_left_alone() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    let pin = pin_of(&nm, "eth0").await;
    assert_eq!(toggle_on(&nm, &pin).await, Toggled::Done);
    // It is down now, and the pin says it was up.
    assert_eq!(toggle_on(&nm, &pin).await, Toggled::Changed);
    assert_eq!(fake.log(), ["Disconnect"]);
}

#[tokio::test]
async fn what_a_device_does_is_followed_and_told() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    let (tell, mut told) = mpsc::channel(1);
    let following = tokio::spawn({
        let nm = nm.clone();
        async move { follow_on(&nm, &tell).await }
    });
    // Until the rule is on the bus a change would be missed: wait for the first telling.
    for _ in 0..50 {
        fake.announce(ETH1, "org.freedesktop.NetworkManager.Device")
            .await;
        let told = tokio::time::timeout(Duration::from_millis(700), told.recv()).await;
        if matches!(told, Ok(Some(()))) {
            following.abort();
            return;
        }
    }
    panic!("a change of a device was never told");
}

#[tokio::test]
async fn what_an_access_point_announces_is_never_told() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    let (tell, mut told) = mpsc::channel(1);
    let following = tokio::spawn({
        let nm = nm.clone();
        async move { follow_on(&nm, &tell).await }
    });
    // A device change is told, so the rule is on the bus from then on.
    loop {
        fake.announce(ETH1, "org.freedesktop.NetworkManager.Device")
            .await;
        if tokio::time::timeout(Duration::from_millis(700), told.recv())
            .await
            .is_ok()
        {
            break;
        }
    }
    for _ in 0..20 {
        fake.announce(
            "/org/freedesktop/NetworkManager/AccessPoint/1",
            "org.freedesktop.NetworkManager.AccessPoint",
        )
        .await;
    }
    let told = tokio::time::timeout(Duration::from_millis(1200), told.recv()).await;
    assert!(told.is_err(), "an access point woke the indicator");
    following.abort();
}
