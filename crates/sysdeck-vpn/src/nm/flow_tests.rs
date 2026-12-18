//! The client against a NetworkManager that answers on a private bus.

use super::*;
use crate::{
    fake::{Fake, HOME, WORK, WORK_ACTIVE, uuid_of},
    model::{Kind, VpnState},
};

async fn client(fake: &Fake) -> NetworkManager {
    NetworkManager::new(fake.bus.connect().await)
}

async fn run(fake: &Fake, command: Command) -> Result<Reply, String> {
    client(fake).await.run(&command).await
}

#[tokio::test]
async fn only_the_vpn_profiles_are_listed_the_connected_one_first() {
    let fake = Fake::start().await;
    let vpns = client(&fake).await.snapshot().await.unwrap().vpns;
    let names: Vec<_> = vpns.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(names, ["work", "home"], "the Ethernet profile is left out");
}

#[tokio::test]
async fn a_vpn_that_is_up_says_so_and_how_to_take_it_down() {
    let fake = Fake::start().await;
    let vpns = client(&fake).await.snapshot().await.unwrap().vpns;
    let work = &vpns[0];
    assert_eq!((work.profile.as_str(), &work.kind), (WORK, &Kind::OpenVpn));
    assert_eq!(work.state, VpnState::Connected);
    assert_eq!(work.active.as_deref(), Some(WORK_ACTIVE));
}

#[tokio::test]
async fn a_vpn_that_is_not_up_is_inactive_with_no_connection() {
    let fake = Fake::start().await;
    let vpns = client(&fake).await.snapshot().await.unwrap().vpns;
    let home = &vpns[1];
    assert_eq!(
        (home.profile.as_str(), &home.kind),
        (HOME, &Kind::WireGuard)
    );
    assert_eq!(
        (home.state, home.active.as_deref()),
        (VpnState::Inactive, None)
    );
}

#[tokio::test]
async fn without_networkmanager_on_the_bus_it_is_reported_as_unavailable() {
    let bus = sysdeck_testutil::PrivateBus::start();
    let nm = NetworkManager::new(bus.connect().await);
    assert_eq!(nm.snapshot().await, Err(Failure::Unavailable));
}

#[tokio::test]
async fn a_vpn_is_connected_without_a_device_and_disconnected_by_its_connection() {
    let fake = Fake::start().await;
    run(
        &fake,
        Command::Connect {
            profile: HOME.into(),
        },
    )
    .await
    .unwrap();
    run(
        &fake,
        Command::Disconnect {
            active: WORK_ACTIVE.into(),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        fake.log(),
        [
            format!("Activate {HOME} / /"),
            format!("Deactivate {WORK_ACTIVE}")
        ]
    );
}

#[tokio::test]
async fn a_vpn_is_deleted() {
    let fake = Fake::start().await;
    run(
        &fake,
        Command::Delete {
            profile: HOME.into(),
            uuid: uuid_of("home"),
        },
    )
    .await
    .unwrap();
    assert_eq!(fake.log(), ["Delete home"]);
}

#[tokio::test]
async fn a_path_now_held_by_another_profile_deletes_nothing_and_says_so() {
    let fake = Fake::start().await;
    let command = Command::Delete {
        profile: HOME.into(),
        uuid: uuid_of("work"),
    };
    let error = run(&fake, command).await.unwrap_err();
    assert_eq!(error, rust_i18n::t!("profile_changed"));
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn the_listed_vpns_carry_their_uuid() {
    let fake = Fake::start().await;
    let vpns = client(&fake).await.snapshot().await.unwrap().vpns;
    let uuids: Vec<_> = vpns.iter().map(|v| v.uuid.as_deref().unwrap()).collect();
    assert!(
        uuids.contains(&"uuid-work") && uuids.contains(&"uuid-home"),
        "{uuids:?}"
    );
}

#[tokio::test]
async fn a_path_outside_networkmanager_is_never_called() {
    let fake = Fake::start().await;
    let outside = "/org/bluez/hci0".to_owned();
    for command in [
        Command::Connect {
            profile: outside.clone(),
        },
        Command::Disconnect {
            active: outside.clone(),
        },
        Command::Delete {
            profile: outside.clone(),
            uuid: uuid_of("home"),
        },
    ] {
        let error = run(&fake, command).await.unwrap_err();
        assert!(error.contains("not a NetworkManager object"), "{error}");
    }
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn connecting_and_disconnecting_show_in_the_next_reading() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    nm.run(&Command::Disconnect {
        active: WORK_ACTIVE.into(),
    })
    .await
    .unwrap();
    let after = nm.snapshot().await.unwrap();
    let work = after.vpns.iter().find(|v| v.profile == WORK).unwrap();
    assert_eq!(
        (work.state, work.active.as_deref()),
        (VpnState::Inactive, None)
    );
    nm.run(&Command::Connect {
        profile: HOME.into(),
    })
    .await
    .unwrap();
    let home = nm.snapshot().await.unwrap().vpns;
    let home = home.iter().find(|v| v.profile == HOME).unwrap();
    assert_eq!(home.state, VpnState::Connected);
}

#[tokio::test]
async fn changes_are_announced() {
    use futures_util::StreamExt;
    let fake = Fake::start().await;
    let mut changes = client(&fake).await.changes().await.unwrap();
    let outsider = client(&fake).await;
    outsider
        .run(&Command::Disconnect {
            active: WORK_ACTIVE.into(),
        })
        .await
        .unwrap();
    assert!(changes.next().await.is_some());
}

#[tokio::test]
async fn a_vpn_that_is_up_shows_its_address_inside_the_network_and_no_link_local_one() {
    let fake = Fake::start().await;
    let vpns = client(&fake).await.snapshot().await.unwrap().vpns;
    assert_eq!(vpns[0].addresses, ["10.8.0.2/24"]);
}

#[tokio::test]
async fn a_vpn_that_is_not_up_has_no_address() {
    let fake = Fake::start().await;
    let vpns = client(&fake).await.snapshot().await.unwrap().vpns;
    assert!(vpns[1].addresses.is_empty());
}
