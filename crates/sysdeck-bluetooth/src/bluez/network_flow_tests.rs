//! The commands that share the connection and use a phone's network, through the client.

use super::*;
use crate::fake::{ADAPTER, Fake, PHONE_ADDRESS, SPEAKER, serve_nm};

async fn client(fake: &Fake) -> Bluez {
    Bluez::new(fake.bus.connect().await)
}

#[tokio::test]
async fn the_reading_says_when_the_connection_is_shared_and_which_device_offers_a_network() {
    let fake = Fake::start(None).await;
    let _nm = serve_nm(&fake.bus, fake.calls.clone(), false).await;
    let bluez = client(&fake).await;
    let before = bluez.snapshot().await.unwrap();
    assert!(!before.adapter.unwrap().sharing);
    let share = Command::Share {
        adapter: ADAPTER.into(),
        on: true,
    };
    bluez.run(&share).await.unwrap();
    let after = bluez.snapshot().await.unwrap();
    assert!(after.adapter.unwrap().sharing);
    let speaker = after.devices.iter().find(|d| d.path == SPEAKER).unwrap();
    assert_eq!(
        speaker.network,
        Some(false),
        "it offers a network, not in use"
    );
    let gadget = after.devices.iter().find(|d| d.path != SPEAKER).unwrap();
    assert_eq!(gadget.network, None);
}

#[tokio::test]
async fn sharing_is_stopped_and_the_reading_follows() {
    let fake = Fake::start(None).await;
    let _nm = serve_nm(&fake.bus, fake.calls.clone(), true).await;
    let bluez = client(&fake).await;
    for on in [true, false] {
        let command = Command::Share {
            adapter: ADAPTER.into(),
            on,
        };
        bluez.run(&command).await.unwrap();
        assert_eq!(bluez.snapshot().await.unwrap().adapter.unwrap().sharing, on);
    }
}

#[tokio::test]
async fn a_phone_network_is_used_through_the_client() {
    let fake = Fake::start(None).await;
    let _nm = serve_nm(&fake.bus, fake.calls.clone(), false).await;
    let command = Command::UseNetwork {
        device: SPEAKER.into(),
        address: PHONE_ADDRESS.into(),
        name: "Speaker".into(),
        on: true,
    };
    client(&fake).await.run(&command).await.unwrap();
    assert!(fake.log().iter().any(|l| l.starts_with("Activate")));
}

#[tokio::test]
async fn an_object_that_is_not_bluezs_is_never_called_for_these_commands() {
    let fake = Fake::start(None).await;
    let _nm = serve_nm(&fake.bus, fake.calls.clone(), false).await;
    let bluez = client(&fake).await;
    let share = Command::Share {
        adapter: "/org/freedesktop/NetworkManager".into(),
        on: true,
    };
    assert!(bluez.run(&share).await.is_err());
    let network = Command::UseNetwork {
        device: "/org/freedesktop/NetworkManager/Devices/8".into(),
        address: PHONE_ADDRESS.into(),
        name: "x".into(),
        on: true,
    };
    assert!(bluez.run(&network).await.is_err());
    assert!(fake.log().is_empty());
}
