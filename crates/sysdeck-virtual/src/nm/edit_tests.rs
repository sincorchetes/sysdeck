//! Reading and saving the IP settings of a profile, against the fake NetworkManager.

use std::net::Ipv4Addr;

use sysdeck_core::netconf::{Cidr, IpConfig, Ipv4Settings, Method};

use super::*;
use crate::fake::{BR0, BRIDGE_PROFILE, Fake};

fn manual() -> IpConfig {
    IpConfig {
        v4: Ipv4Settings {
            method: Method::Manual,
            addresses: vec![Cidr {
                address: Ipv4Addr::new(10, 0, 0, 2),
                prefix: 24,
            }],
            ..Ipv4Settings::default()
        },
        ..IpConfig::default()
    }
}

fn save(ip: IpConfig, reapply: bool) -> Command {
    Command::Save {
        interface: BR0.into(),
        profile: BRIDGE_PROFILE.into(),
        ip: Box::new(ip),
        reapply,
    }
}

async fn client(fake: &Fake) -> NetworkManager {
    NetworkManager::new(fake.bus.connect().await)
}

#[tokio::test]
async fn a_profile_without_settings_is_read_as_automatic() {
    let fake = Fake::start().await;
    let load = Command::Load {
        profile: BRIDGE_PROFILE.into(),
    };
    assert_eq!(
        client(&fake).await.run(&load).await,
        Ok(Reply::Loaded(IpConfig::default()))
    );
}

#[tokio::test]
async fn saved_settings_are_kept_and_an_interface_that_is_up_is_connected_again() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    assert_eq!(nm.run(&save(manual(), true)).await, Ok(Reply::Done));
    assert_eq!(
        fake.log(),
        [
            "Update".to_owned(),
            format!("Activate {BRIDGE_PROFILE} {BR0} /")
        ]
    );
    let load = Command::Load {
        profile: BRIDGE_PROFILE.into(),
    };
    assert_eq!(nm.run(&load).await, Ok(Reply::Loaded(manual())));
}

#[tokio::test]
async fn an_interface_that_is_down_is_saved_and_not_connected() {
    let fake = Fake::start().await;
    client(&fake)
        .await
        .run(&save(manual(), false))
        .await
        .unwrap();
    assert_eq!(fake.log(), ["Update"]);
}

#[tokio::test]
async fn settings_that_do_not_pass_the_checks_are_not_saved_and_nothing_is_activated() {
    let fake = Fake::start().await;
    let bad = IpConfig {
        v4: Ipv4Settings {
            method: Method::Manual,
            ..Ipv4Settings::default()
        },
        ..IpConfig::default()
    };
    assert!(client(&fake).await.run(&save(bad, true)).await.is_err());
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn a_profile_outside_the_saved_ones_is_never_called() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    let outside = Command::Load {
        profile: "/org/bluez/hci0".into(),
    };
    assert!(nm.run(&outside).await.is_err());
    let device = Command::Save {
        interface: BR0.into(),
        profile: BR0.into(),
        ip: Box::default(),
        reapply: true,
    };
    assert!(nm.run(&device).await.is_err());
    assert!(fake.log().is_empty());
}
