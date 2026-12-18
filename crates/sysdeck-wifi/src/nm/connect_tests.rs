//! Joining and forgetting networks, against the fake NetworkManager and on their own.

use super::connect::{NewProfile, Section};
use super::{
    connect::{new_hidden_profile, new_profile},
    *,
};
use crate::fake::{Fake, HOME_WEAK, PROFILE, PROFILE_UUID, WLAN};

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
        password: password.map(|text| Secret::for_security(Security::Wpa2, text).unwrap()),
        keep: false,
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

fn forget(uuid: &str) -> Command {
    Command::Forget {
        profile: PROFILE.into(),
        uuid: uuid.into(),
    }
}

#[tokio::test]
async fn a_saved_network_carries_the_uuid_of_its_profile() {
    let fake = Fake::start().await;
    let nm = NetworkManager::new(fake.bus.connect().await);
    let networks = nm.snapshot().await.unwrap().networks;
    assert_eq!(networks[0].saved_uuid.as_deref(), Some(PROFILE_UUID));
    assert_eq!(networks[1].saved_uuid, None);
}

#[tokio::test]
async fn a_profile_is_deleted() {
    let fake = Fake::start().await;
    run(&fake, forget(PROFILE_UUID)).await.unwrap();
    assert_eq!(fake.log(), ["Delete"]);
}

#[tokio::test]
async fn a_path_now_held_by_another_profile_deletes_nothing_and_says_so() {
    let fake = Fake::start().await;
    let error = run(&fake, forget("another-profile")).await.unwrap_err();
    assert_eq!(error, rust_i18n::t!("profile_changed"));
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn what_cannot_be_set_up_or_lacks_a_password_sends_nothing() {
    let fake = Fake::start().await;
    for command in [
        join(Security::Wpa3Enterprise, None),
        join(Security::Wep, None),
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
            uuid: PROFILE_UUID.into(),
        },
        Command::Join {
            interface: WLAN.into(),
            access_point: outside,
            security: Security::Open,
            password: None,
            keep: false,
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
    let profile = new_profile(b"cafe", Security::Open, None, false).unwrap();
    assert!(profile.contains_key("802-11-wireless"));
    assert!(!profile.contains_key("802-11-wireless-security"));
}

#[test]
fn the_name_of_the_profile_is_cleaned_but_the_ssid_keeps_its_bytes() {
    let profile = new_profile(b"a\x1b\xffb", Security::Open, None, false).unwrap();
    let id: &str = (&profile["connection"]["id"]).try_into().unwrap();
    assert_eq!(id, "a?\u{fffd}b");
    let array: zbus::Array = profile["802-11-wireless"]["ssid"].downcast_ref().unwrap();
    let ssid: Vec<u8> = array.iter().map(|b| b.downcast_ref().unwrap()).collect();
    assert_eq!(ssid, b"a\x1b\xffb");
}

#[test]
fn a_hidden_profile_is_marked_hidden_and_keeps_the_name_bytes() {
    let profile = new_hidden_profile(b"secret", Security::Open, None, false).unwrap();
    let hidden: bool = (&profile["802-11-wireless"]["hidden"]).try_into().unwrap();
    assert!(hidden);
    assert!(!profile.contains_key("802-11-wireless-security"));
}

#[test]
fn a_visible_profile_is_not_marked_hidden() {
    let profile = new_profile(b"cafe", Security::Open, None, false).unwrap();
    assert!(!profile["802-11-wireless"].contains_key("hidden"));
}

#[test]
fn a_hidden_network_that_needs_a_password_and_has_none_is_refused() {
    assert!(new_hidden_profile(b"secret", Security::Wpa2, None, false).is_err());
    assert!(new_hidden_profile(b"secret", Security::Wep, None, false).is_err());
}

fn wireless_security(profile: &NewProfile) -> &Section {
    &profile["802-11-wireless-security"]
}

fn text_of<'a>(section: &'a Section, key: &str) -> &'a str {
    (&section[key]).try_into().unwrap()
}

#[test]
fn a_wep_profile_carries_its_key_as_a_key_and_uses_open_authentication() {
    let key = Secret::for_security(Security::Wep, "abcde").unwrap();
    let profile = new_profile(b"old", Security::Wep, Some(&key), false).unwrap();
    let section = wireless_security(&profile);
    assert_eq!(text_of(section, "key-mgmt"), "none");
    assert_eq!(text_of(section, "wep-key0"), "abcde");
    assert_eq!(text_of(section, "auth-alg"), "open");
    let kind: u32 = (&section["wep-key-type"]).try_into().unwrap();
    assert_eq!(kind, 1);
}

#[test]
fn an_owe_profile_is_encrypted_with_no_secret() {
    let profile = new_profile(b"enhanced", Security::Owe, None, false).unwrap();
    let section = wireless_security(&profile);
    assert_eq!(text_of(section, "key-mgmt"), "owe");
    assert!(!section.contains_key("psk"));
}

fn flag_of(section: &Section, key: &str) -> u32 {
    (&section[key]).try_into().unwrap()
}

#[test]
fn a_password_kept_in_the_keyring_is_owned_by_an_agent_and_not_by_the_profile() {
    let key = Secret::for_security(Security::Wpa2, "12345678").unwrap();
    for (security, flags) in [(Security::Wpa2, "psk-flags"), (Security::Wpa3, "psk-flags")] {
        let kept = new_profile(b"cafe", security, Some(&key), true).unwrap();
        assert_eq!(flag_of(wireless_security(&kept), flags), 1, "{security:?}");
        let own = new_profile(b"cafe", security, Some(&key), false).unwrap();
        assert_eq!(flag_of(wireless_security(&own), flags), 0, "{security:?}");
    }
    let wep = Secret::for_security(Security::Wep, "abcde").unwrap();
    let kept = new_profile(b"old", Security::Wep, Some(&wep), true).unwrap();
    assert_eq!(flag_of(wireless_security(&kept), "wep-key-flags"), 1);
    let own = new_profile(b"old", Security::Wep, Some(&wep), false).unwrap();
    assert_eq!(flag_of(wireless_security(&own), "wep-key-flags"), 0);
}

#[test]
fn a_hidden_network_keeps_its_password_the_same_way() {
    let key = Secret::for_security(Security::Wpa2, "12345678").unwrap();
    let kept = new_hidden_profile(b"cafe", Security::Wpa2, Some(&key), true).unwrap();
    assert_eq!(flag_of(wireless_security(&kept), "psk-flags"), 1);
    assert!(kept["802-11-wireless"].contains_key("hidden"));
}

#[test]
fn a_network_with_no_password_has_no_flag_to_set() {
    let open = new_profile(b"cafe", Security::Open, None, true).unwrap();
    assert!(!open.contains_key("802-11-wireless-security"));
}

#[tokio::test]
async fn a_hidden_network_is_saved_and_joined_by_its_name() {
    let fake = Fake::start().await;
    let command = Command::JoinHidden {
        interface: WLAN.into(),
        name: "secret-net".into(),
        security: Security::Wpa2,
        password: Secret::for_security(Security::Wpa2, "12345678"),
        keep: false,
    };
    run(&fake, command).await.unwrap();
    let log = fake.log();
    assert_eq!(log.len(), 1, "{log:?}");
    assert!(
        log[0].starts_with("Add secret-net wpa-psk 12345678"),
        "{log:?}"
    );
}
