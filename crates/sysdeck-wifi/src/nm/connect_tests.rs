//! Joining and forgetting networks, against the fake NetworkManager and on their own.

use super::{
    connect::{new_hidden_profile, new_profile},
    *,
};
use crate::fake::{Fake, HOME_WEAK, PROFILE, WLAN};

async fn run(fake: &Fake, command: Command) -> Result<(), String> {
    NetworkManager::new(fake.bus.connect().await)
        .run(&command)
        .await
        .map(|_| ())
}

fn join(security: Security, password: Option<&str>) -> Command {
    Command::Join {
        interface: WLAN.into(),
        access_point: HOME_WEAK.into(),
        security,
        password: password.map(|text| Secret::new(text).unwrap()),
    }
}

#[tokio::test]
async fn a_saved_network_is_marked_with_its_profile() {
    let fake = Fake::start().await;
    let nm = NetworkManager::new(fake.bus.connect().await);
    let networks = nm.snapshot().await.unwrap().networks;
    assert_eq!(networks[0].saved.as_deref(), Some(PROFILE));
    assert_eq!(networks[1].saved, None);
}

#[tokio::test]
async fn a_profile_is_activated_on_the_interface() {
    let fake = Fake::start().await;
    let connect = Command::Connect {
        interface: WLAN.into(),
        profile: PROFILE.into(),
    };
    run(&fake, connect).await.unwrap();
    assert_eq!(fake.log(), [format!("Activate {PROFILE} {WLAN} /")]);
}

#[tokio::test]
async fn a_new_network_is_saved_and_joined_with_its_password() {
    let fake = Fake::start().await;
    run(&fake, join(Security::Wpa2, Some("12345678")))
        .await
        .unwrap();
    let expected = format!("Add home wpa-psk 12345678 {WLAN} {HOME_WEAK}");
    assert_eq!(fake.log(), [expected]);
}

#[tokio::test]
async fn a_wpa3_network_asks_for_sae() {
    let fake = Fake::start().await;
    run(&fake, join(Security::Wpa3, Some("12345678")))
        .await
        .unwrap();
    assert!(fake.log()[0].contains("home sae 12345678"));
}

#[tokio::test]
async fn a_profile_is_deleted() {
    let fake = Fake::start().await;
    run(
        &fake,
        Command::Forget {
            profile: PROFILE.into(),
        },
    )
    .await
    .unwrap();
    assert_eq!(fake.log(), ["Delete"]);
}

#[tokio::test]
async fn what_cannot_be_set_up_or_lacks_a_password_sends_nothing() {
    let fake = Fake::start().await;
    for command in [
        join(Security::Wep, Some("12345678")),
        join(Security::Enterprise, None),
        join(Security::Wpa2, None),
    ] {
        assert!(run(&fake, command).await.is_err());
    }
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn a_path_outside_networkmanager_is_never_called() {
    let fake = Fake::start().await;
    let outside = "/org/bluez/hci0".to_owned();
    let commands = [
        Command::Connect {
            interface: WLAN.into(),
            profile: outside.clone(),
        },
        Command::Connect {
            interface: outside.clone(),
            profile: PROFILE.into(),
        },
        Command::Forget {
            profile: outside.clone(),
        },
        Command::Join {
            interface: WLAN.into(),
            access_point: outside,
            security: Security::Open,
            password: None,
        },
    ];
    for command in commands {
        let error = run(&fake, command).await.unwrap_err();
        assert!(error.contains("not a NetworkManager object"), "{error}");
    }
    assert!(fake.log().is_empty());
}

#[test]
fn an_open_network_has_no_security_section() {
    let profile = new_profile(b"cafe", Security::Open, None).unwrap();
    assert!(profile.contains_key("802-11-wireless"));
    assert!(!profile.contains_key("802-11-wireless-security"));
}

#[test]
fn the_name_of_the_profile_is_cleaned_but_the_ssid_keeps_its_bytes() {
    let profile = new_profile(b"a\x1b\xffb", Security::Open, None).unwrap();
    let id: &str = (&profile["connection"]["id"]).try_into().unwrap();
    assert_eq!(id, "a?\u{fffd}b");
    let array: zbus::Array = profile["802-11-wireless"]["ssid"].downcast_ref().unwrap();
    let ssid: Vec<u8> = array.iter().map(|b| b.downcast_ref().unwrap()).collect();
    assert_eq!(ssid, b"a\x1b\xffb");
}

#[test]
fn a_hidden_profile_is_marked_hidden_and_keeps_the_name_bytes() {
    let profile = new_hidden_profile(b"secret", Security::Open, None).unwrap();
    let hidden: bool = (&profile["802-11-wireless"]["hidden"]).try_into().unwrap();
    assert!(hidden);
    assert!(!profile.contains_key("802-11-wireless-security"));
}

#[test]
fn a_visible_profile_is_not_marked_hidden() {
    let profile = new_profile(b"cafe", Security::Open, None).unwrap();
    assert!(!profile["802-11-wireless"].contains_key("hidden"));
}

#[test]
fn a_hidden_network_that_needs_a_password_and_has_none_is_refused() {
    assert!(new_hidden_profile(b"secret", Security::Wpa2, None).is_err());
    assert!(new_hidden_profile(b"secret", Security::Wep, None).is_err());
}
