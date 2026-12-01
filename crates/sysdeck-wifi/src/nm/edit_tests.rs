//! Reading and saving the settings of a profile, against the fake NetworkManager.

use std::net::Ipv4Addr;

use sysdeck_core::netconf::{Cidr, Ipv4Settings, Ipv6Settings, Method};

use super::*;
use crate::fake::{Fake, PROFILE, WLAN};

fn manual() -> IpConfig {
    IpConfig {
        v4: Ipv4Settings {
            method: Method::Manual,
            addresses: vec![Cidr {
                address: Ipv4Addr::new(192, 168, 1, 5),
                prefix: 24,
            }],
            gateway: Some(Ipv4Addr::new(192, 168, 1, 1)),
            dns: vec![Ipv4Addr::new(1, 1, 1, 1)],
            ..Ipv4Settings::default()
        },
        v6: Ipv6Settings {
            method: Method::Manual,
            addresses: vec![Cidr {
                address: "fd00:1::5".parse().unwrap(),
                prefix: 64,
            }],
            ..Ipv6Settings::default()
        },
    }
}

fn save_with(ip: IpConfig, reapply: bool) -> Command {
    Command::Save {
        interface: WLAN.into(),
        profile: PROFILE.into(),
        ip: Box::new(ip),
        reapply,
    }
}

fn load() -> Command {
    Command::Load {
        profile: PROFILE.into(),
    }
}

async fn client(fake: &Fake) -> NetworkManager {
    NetworkManager::new(fake.bus.connect().await)
}

#[tokio::test]
async fn a_profile_without_settings_is_read_as_automatic() {
    let fake = Fake::start().await;
    let reply = client(&fake).await.run(&load()).await;
    assert_eq!(reply, Ok(Reply::Loaded(IpConfig::default())));
}

#[tokio::test]
async fn saved_settings_are_kept_in_the_profile_and_the_interface_is_connected_again() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    assert_eq!(nm.run(&save_with(manual(), true)).await, Ok(Reply::Done));
    assert_eq!(
        fake.log(),
        [
            "Update psk=12345678".to_owned(),
            format!("Activate {PROFILE} {WLAN} /")
        ]
    );
    assert_eq!(nm.run(&load()).await, Ok(Reply::Loaded(manual())));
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
    let result = client(&fake).await.run(&save_with(bad, true)).await;
    assert!(result.is_err());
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
        interface: WLAN.into(),
        profile: WLAN.into(),
        ip: Box::default(),
        reapply: true,
    };
    assert!(nm.run(&device).await.is_err());
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn a_network_that_is_not_the_connected_one_is_saved_without_switching_to_it() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    assert_eq!(nm.run(&save_with(manual(), false)).await, Ok(Reply::Done));
    assert_eq!(fake.log(), ["Update psk=12345678"]);
}

#[tokio::test]
async fn saving_a_profile_sends_its_password_again_so_it_is_not_lost() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    nm.run(&save_with(manual(), false)).await.unwrap();
    assert!(fake.log()[0].ends_with("psk=12345678"), "{:?}", fake.log());
}
