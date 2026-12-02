//! Reading and saving how a saved wired profile behaves, against the fake NetworkManager.

use sysdeck_core::wired_settings::{MacMode, Metered, Negotiation, WakeOnLan, WiredSettings};

use super::*;
use crate::fake::{ETH0, Fake, PROFILE};

fn chosen() -> WiredSettings {
    WiredSettings {
        autoconnect: false,
        priority: 30,
        metered: Metered::No,
        mac: MacMode::Random,
        mtu: 9000,
        negotiation: Negotiation::Fixed {
            speed: 1000,
            full_duplex: true,
        },
        wake_on_lan: WakeOnLan::Magic,
    }
}

fn load() -> Command {
    Command::LoadSettings {
        profile: PROFILE.into(),
    }
}

fn save(settings: WiredSettings, reapply: bool) -> Command {
    Command::SaveSettings {
        interface: ETH0.into(),
        profile: PROFILE.into(),
        settings: Box::new(settings),
        reapply,
    }
}

async fn client(fake: &Fake) -> NetworkManager {
    NetworkManager::new(fake.bus.connect().await)
}

#[tokio::test]
async fn a_profile_with_nothing_set_reads_as_the_defaults() {
    let fake = Fake::start().await;
    let Ok(Reply::Behavior(found)) = client(&fake).await.run(&load()).await else {
        panic!("the settings were not read");
    };
    assert!(found.autoconnect);
    assert_eq!((found.mtu, found.negotiation), (0, Negotiation::Default));
}

#[tokio::test]
async fn saved_settings_are_kept_and_the_interface_in_use_is_connected_again() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    assert_eq!(nm.run(&save(chosen(), true)).await, Ok(Reply::Done));
    assert_eq!(
        fake.log(),
        ["Update".to_owned(), format!("Activate {PROFILE} {ETH0} /")]
    );
    assert_eq!(
        nm.run(&load()).await,
        Ok(Reply::Behavior(Box::new(chosen())))
    );
}

#[tokio::test]
async fn an_interface_that_is_down_is_saved_and_not_connected() {
    let fake = Fake::start().await;
    client(&fake)
        .await
        .run(&save(chosen(), false))
        .await
        .unwrap();
    assert_eq!(fake.log(), ["Update"]);
}

#[tokio::test]
async fn settings_that_do_not_pass_the_checks_are_not_saved_and_nothing_is_activated() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    for bad in [
        WiredSettings {
            priority: 5000,
            ..chosen()
        },
        WiredSettings {
            mtu: 10,
            ..chosen()
        },
        WiredSettings {
            negotiation: Negotiation::Fixed {
                speed: 777,
                full_duplex: true,
            },
            ..chosen()
        },
    ] {
        assert!(nm.run(&save(bad, true)).await.is_err());
    }
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn a_profile_outside_the_saved_ones_is_never_called() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    let outside = Command::LoadSettings {
        profile: "/org/bluez/hci0".into(),
    };
    assert!(nm.run(&outside).await.is_err());
    let save = Command::SaveSettings {
        interface: ETH0.into(),
        profile: ETH0.into(),
        settings: Box::new(chosen()),
        reapply: true,
    };
    assert!(nm.run(&save).await.is_err());
    assert!(fake.log().is_empty());
}
