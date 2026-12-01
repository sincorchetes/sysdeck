//! Reading and saving the IP settings of a VPN profile, against the fake NetworkManager.

use std::net::Ipv4Addr;

use sysdeck_core::netconf::{Cidr, Ipv4Settings, Method};

use super::*;
use crate::fake::{Fake, HOME, WORK};

fn manual() -> IpConfig {
    IpConfig {
        v4: Ipv4Settings {
            method: Method::Manual,
            addresses: vec![Cidr {
                address: Ipv4Addr::new(10, 8, 0, 2),
                prefix: 24,
            }],
            dns: vec![Ipv4Addr::new(10, 8, 0, 1)],
            ..Ipv4Settings::default()
        },
        ..IpConfig::default()
    }
}

fn save(profile: &str, ip: IpConfig, reapply: bool) -> Command {
    Command::Save {
        profile: profile.into(),
        ip: Box::new(ip),
        reapply,
    }
}

async fn run(fake: &Fake, command: Command) -> Result<Reply, String> {
    NetworkManager::new(fake.bus.connect().await)
        .run(&command)
        .await
}

#[tokio::test]
async fn a_profile_without_ip_settings_is_read_as_automatic() {
    let fake = Fake::start().await;
    let reply = run(
        &fake,
        Command::Load {
            profile: WORK.into(),
        },
    )
    .await;
    assert_eq!(reply, Ok(Reply::Loaded(Box::default())));
}

#[tokio::test]
async fn saved_settings_are_kept_in_the_profile_and_a_vpn_that_is_up_is_connected_again() {
    let fake = Fake::start().await;
    assert_eq!(
        run(&fake, save(WORK, manual(), true)).await,
        Ok(Reply::Done)
    );
    assert_eq!(
        fake.log(),
        [
            "Update work secrets=password=hunter2".to_owned(),
            format!("Activate {WORK} / /")
        ]
    );
    let loaded = run(
        &fake,
        Command::Load {
            profile: WORK.into(),
        },
    )
    .await;
    assert_eq!(loaded, Ok(Reply::Loaded(Box::new(manual()))));
}

#[tokio::test]
async fn saving_sends_the_secrets_of_the_vpn_again_so_they_are_not_lost() {
    let fake = Fake::start().await;
    run(&fake, save(WORK, manual(), false)).await.unwrap();
    assert_eq!(fake.log(), ["Update work secrets=password=hunter2"]);
}

#[tokio::test]
async fn a_vpn_that_is_down_is_saved_without_being_connected() {
    let fake = Fake::start().await;
    run(&fake, save(HOME, manual(), false)).await.unwrap();
    assert_eq!(fake.log(), ["Update home secrets=-"]);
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
    assert!(run(&fake, save(WORK, bad, true)).await.is_err());
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn a_profile_outside_the_saved_ones_is_never_called() {
    let fake = Fake::start().await;
    let load = Command::Load {
        profile: "/org/bluez/hci0".into(),
    };
    assert!(run(&fake, load).await.is_err());
    let active = "/org/freedesktop/NetworkManager/ActiveConnection/1";
    assert!(run(&fake, save(active, manual(), true)).await.is_err());
    assert!(fake.log().is_empty());
}
