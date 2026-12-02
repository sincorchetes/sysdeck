//! Reading and saving how a saved network behaves, against the fake NetworkManager.

use sysdeck_core::wifi_settings::{Band, MacMode, Metered, PowerSave, WifiSettings};

use super::*;
use crate::fake::{Fake, PROFILE, WLAN};

fn chosen() -> WifiSettings {
    WifiSettings {
        autoconnect: false,
        priority: 30,
        metered: Metered::Yes,
        mac: MacMode::Stable,
        bssid: "AA:BB:CC:DD:EE:FF".into(),
        band: Band::A,
        power_save: PowerSave::Disable,
    }
}

fn load() -> Command {
    Command::LoadSettings {
        profile: PROFILE.into(),
    }
}

fn save(settings: WifiSettings, reapply: bool) -> Command {
    Command::SaveSettings {
        interface: WLAN.into(),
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
    assert_eq!((found.priority, found.band), (0, Band::Any));
}

#[tokio::test]
async fn saved_settings_are_kept_in_the_profile_and_the_network_in_use_is_connected_again() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    assert_eq!(nm.run(&save(chosen(), true)).await, Ok(Reply::Done));
    assert_eq!(
        fake.log(),
        [
            "Update psk=12345678".to_owned(),
            format!("Activate {PROFILE} {WLAN} /")
        ],
        "the password goes again with the profile"
    );
    assert_eq!(
        nm.run(&load()).await,
        Ok(Reply::Behavior(Box::new(chosen())))
    );
}

#[tokio::test]
async fn a_network_that_is_not_in_use_is_saved_and_not_connected() {
    let fake = Fake::start().await;
    client(&fake)
        .await
        .run(&save(chosen(), false))
        .await
        .unwrap();
    assert_eq!(fake.log(), ["Update psk=12345678"]);
}

#[tokio::test]
async fn settings_that_do_not_pass_the_checks_are_not_saved_and_nothing_is_activated() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    for bad in [
        WifiSettings {
            priority: 5000,
            ..chosen()
        },
        WifiSettings {
            bssid: "nope".into(),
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
        interface: WLAN.into(),
        profile: WLAN.into(),
        settings: Box::new(chosen()),
        reapply: true,
    };
    assert!(nm.run(&save).await.is_err());
    assert!(fake.log().is_empty());
}
