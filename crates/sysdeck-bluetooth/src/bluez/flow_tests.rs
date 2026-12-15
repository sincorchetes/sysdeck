//! The client against a BlueZ that answers on a private bus.

use super::*;
use crate::fake::{ADAPTER, Fake, NEW, SPEAKER};

async fn client(fake: &Fake) -> Bluez {
    Bluez::new(fake.bus.connect().await)
}

fn device<'a>(snapshot: &'a Snapshot, path: &str) -> &'a crate::model::Device {
    snapshot.devices.iter().find(|d| d.path == path).unwrap()
}

#[tokio::test]
async fn the_state_of_the_adapter_and_its_devices_is_read() {
    let fake = Fake::start(None).await;
    let snapshot = client(&fake).await.snapshot().await.unwrap();
    let adapter = snapshot.adapter.as_ref().unwrap();
    assert_eq!(adapter.path, ADAPTER);
    assert_eq!(adapter.alias, "laptop");
    assert!(adapter.powered && !adapter.discovering);
    assert_eq!(snapshot.devices.len(), 2);
    assert!(device(&snapshot, SPEAKER).paired);
    assert!(!device(&snapshot, NEW).paired);
}

#[tokio::test]
async fn without_bluez_on_the_bus_it_is_reported_as_unavailable() {
    let bus = sysdeck_testutil::PrivateBus::start();
    let bluez = Bluez::new(bus.connect().await);
    assert_eq!(bluez.snapshot().await, Err(Failure::Unavailable));
}

#[tokio::test]
async fn the_adapter_is_turned_off_and_on() {
    let fake = Fake::start(None).await;
    let bluez = client(&fake).await;
    let off = Command::Power {
        adapter: ADAPTER.into(),
        on: false,
    };
    bluez.run(&off).await.unwrap();
    assert!(!bluez.snapshot().await.unwrap().adapter.unwrap().powered);
    let on = Command::Power {
        adapter: ADAPTER.into(),
        on: true,
    };
    bluez.run(&on).await.unwrap();
    assert!(bluez.snapshot().await.unwrap().adapter.unwrap().powered);
    assert_eq!(fake.log(), ["Powered false", "Powered true"]);
}

#[tokio::test]
async fn scanning_starts_and_stops() {
    let fake = Fake::start(None).await;
    let bluez = client(&fake).await;
    let scan = |on| Command::Scan {
        adapter: ADAPTER.into(),
        on,
    };
    bluez.run(&scan(true)).await.unwrap();
    assert!(bluez.snapshot().await.unwrap().adapter.unwrap().discovering);
    bluez.run(&scan(false)).await.unwrap();
    assert!(!bluez.snapshot().await.unwrap().adapter.unwrap().discovering);
    assert_eq!(fake.log(), ["StartDiscovery", "StopDiscovery"]);
}

#[tokio::test]
async fn a_device_is_connected_and_disconnected() {
    let fake = Fake::start(None).await;
    let bluez = client(&fake).await;
    let device_path = SPEAKER.to_owned();
    let connect = Command::Connect {
        device: device_path.clone(),
    };
    bluez.run(&connect).await.unwrap();
    assert!(device(&bluez.snapshot().await.unwrap(), SPEAKER).connected);
    let disconnect = Command::Disconnect {
        device: device_path,
    };
    bluez.run(&disconnect).await.unwrap();
    assert!(!device(&bluez.snapshot().await.unwrap(), SPEAKER).connected);
}

#[tokio::test]
async fn a_device_is_trusted_and_untrusted() {
    let fake = Fake::start(None).await;
    let bluez = client(&fake).await;
    let trust = |on| Command::Trust {
        device: SPEAKER.into(),
        on,
    };
    bluez.run(&trust(true)).await.unwrap();
    assert!(device(&bluez.snapshot().await.unwrap(), SPEAKER).trusted);
    bluez.run(&trust(false)).await.unwrap();
    assert!(!device(&bluez.snapshot().await.unwrap(), SPEAKER).trusted);
}

#[tokio::test]
async fn forgetting_a_device_names_it_to_the_adapter() {
    let fake = Fake::start(None).await;
    let forget = Command::Forget {
        adapter: ADAPTER.into(),
        device: NEW.into(),
    };
    client(&fake).await.run(&forget).await.unwrap();
    assert_eq!(fake.log(), [format!("RemoveDevice {NEW}")]);
}

#[tokio::test]
async fn the_reason_bluez_gives_for_a_refusal_reaches_the_user() {
    let fake = Fake::start(Some("Input/output error")).await;
    let connect = Command::Connect {
        device: SPEAKER.into(),
    };
    let error = client(&fake).await.run(&connect).await.unwrap_err();
    assert_eq!(error, "Input/output error");
}

#[tokio::test]
async fn a_path_outside_bluez_is_never_called() {
    let fake = Fake::start(None).await;
    let bluez = client(&fake).await;
    let commands = [
        Command::Connect {
            device: "/org/freedesktop/systemd1".into(),
        },
        Command::Power {
            adapter: "not a path".into(),
            on: true,
        },
        Command::Forget {
            adapter: ADAPTER.into(),
            device: "/elsewhere".into(),
        },
    ];
    for command in commands {
        assert!(bluez.run(&command).await.is_err(), "{command:?}");
    }
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn bluez_announces_what_changes() {
    use futures_util::StreamExt;
    let fake = Fake::start(None).await;
    let watcher = client(&fake).await;
    let mut changes = watcher.changes().await.unwrap();
    let power_off = Command::Power {
        adapter: ADAPTER.into(),
        on: false,
    };
    client(&fake).await.run(&power_off).await.unwrap();
    let seen = tokio::time::timeout(std::time::Duration::from_secs(5), changes.next()).await;
    assert!(matches!(seen, Ok(Some(_))), "{seen:?}");
}

#[tokio::test]
async fn being_found_is_set_for_a_while_and_turned_off() {
    let fake = Fake::start(None).await;
    let bluez = client(&fake).await;
    let found = |on| Command::Discoverable {
        adapter: ADAPTER.into(),
        on,
    };
    bluez.run(&found(true)).await.unwrap();
    assert!(
        bluez
            .snapshot()
            .await
            .unwrap()
            .adapter
            .unwrap()
            .discoverable
    );
    bluez.run(&found(false)).await.unwrap();
    assert!(
        !bluez
            .snapshot()
            .await
            .unwrap()
            .adapter
            .unwrap()
            .discoverable
    );
    // The time is set before it is turned on, and only then: turning it off needs none.
    assert_eq!(
        fake.log(),
        [
            "DiscoverableTimeout 120",
            "Discoverable true",
            "Discoverable false"
        ]
    );
}
