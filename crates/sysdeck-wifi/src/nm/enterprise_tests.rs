//! The profile of a network that logs in, on its own and against the fake NetworkManager.

use sysdeck_core::eap::{Eap, Method, Password};

use super::{enterprise::sections, security::Section, *};
use crate::fake::{Fake, HOME_WEAK, WLAN};

fn peap() -> Eap {
    let mut eap = Eap::new(Method::Peap);
    eap.identity = "ana".into();
    eap.password = Password::new("hunter2");
    eap.domain_suffix = "corp.example.org".into();
    eap
}

fn tls() -> Eap {
    let mut eap = Eap::new(Method::Tls);
    eap.identity = "ana".into();
    eap.client_certificate = "/etc/ana.pem".into();
    eap.private_key = "/etc/ana.key".into();
    eap.key_password = Password::new("unlock");
    eap.ca_certificate = "/etc/ca.pem".into();
    eap
}

fn named<'a>(list: &'a [(&'static str, Section)], name: &str) -> &'a Section {
    &list.iter().find(|(n, _)| *n == name).expect(name).1
}

fn text<'a>(section: &'a Section, key: &str) -> &'a str {
    (&section[key]).try_into().unwrap()
}

#[test]
fn the_192_bit_suite_requires_protected_management_frames_and_certificates() {
    let list = sections(Security::Wpa3Enterprise, &tls()).unwrap();
    let wireless = named(&list, "802-11-wireless-security");
    assert_eq!(text(wireless, "key-mgmt"), "wpa-eap-suite-b-192");
    let pmf: u32 = (&wireless["pmf"]).try_into().unwrap();
    assert_eq!(pmf, 3);
    assert!(sections(Security::Wpa3Enterprise, &peap()).is_err());
}

#[test]
fn a_login_that_does_not_pass_the_checks_is_refused_here_too() {
    let mut eap = peap();
    eap.password = None;
    assert!(sections(Security::Enterprise, &eap).is_err());
    let mut eap = tls();
    eap.private_key = "../key".into();
    assert!(sections(Security::Enterprise, &eap).is_err());
}

fn join(target: Target, login: Eap) -> Command {
    Command::JoinEnterprise {
        interface: WLAN.into(),
        target,
        security: Security::Enterprise,
        login: Box::new(login),
    }
}

async fn run(fake: &Fake, command: Command) -> Result<(), String> {
    let nm = NetworkManager::new(fake.bus.connect().await);
    nm.run(&command).await.map(|_| ())
}

#[tokio::test]
async fn a_seen_network_is_saved_and_joined_through_its_access_point() {
    let fake = Fake::start().await;
    run(&fake, join(Target::AccessPoint(HOME_WEAK.into()), peap()))
        .await
        .unwrap();
    let log = fake.log();
    assert_eq!(log.len(), 1, "{log:?}");
    assert!(log[0].ends_with(&format!("{WLAN} {HOME_WEAK}")), "{log:?}");
    assert!(log[0].contains("wpa-eap"), "{log:?}");
}

#[tokio::test]
async fn a_hidden_network_is_saved_and_joined_with_no_access_point() {
    let fake = Fake::start().await;
    run(&fake, join(Target::Hidden("secret".into()), peap()))
        .await
        .unwrap();
    let log = fake.log();
    assert!(log[0].starts_with("Add secret wpa-eap"), "{log:?}");
    assert!(log[0].ends_with(&format!("{WLAN} /")), "{log:?}");
}

#[tokio::test]
async fn an_invalid_login_or_a_path_outside_networkmanager_sends_nothing() {
    let fake = Fake::start().await;
    let mut bad = peap();
    bad.identity.clear();
    assert!(
        run(&fake, join(Target::Hidden("x".into()), bad))
            .await
            .is_err()
    );
    let outside = Target::AccessPoint("/org/bluez/hci0".into());
    assert!(run(&fake, join(outside, peap())).await.is_err());
    assert!(fake.log().is_empty());
}

#[test]
fn a_profile_with_a_login_is_of_its_user_alone() {
    let login = || sections(Security::Enterprise, &peap()).unwrap();
    let profile = enterprise::for_user(connect::profile_with(b"corp", login()), Some("ana"));
    let permissions: Vec<String> = profile["connection"]["permissions"]
        .try_clone()
        .unwrap()
        .try_into()
        .unwrap();
    assert_eq!(permissions, ["user:ana"]);
    let of_system = enterprise::for_user(connect::profile_with(b"corp", login()), None);
    assert!(!of_system["connection"].contains_key("permissions"));
}

#[test]
fn only_a_plain_name_of_a_user_is_taken() {
    for name in ["ana", "ana.b", "a_1-x"] {
        assert!(enterprise::plain_user(name), "{name}");
    }
    let long = "a".repeat(65);
    for name in ["", "ana,user:bob", "ana bob", "ána", long.as_str()] {
        assert!(!enterprise::plain_user(name), "{name}");
    }
    assert!(enterprise::plain_user(&"a".repeat(64)));
}

#[test]
fn a_login_makes_the_two_sections_with_wpa_eap_and_the_login() {
    let list = sections(Security::Enterprise, &peap()).unwrap();
    assert_eq!(
        text(named(&list, "802-11-wireless-security"), "key-mgmt"),
        "wpa-eap"
    );
    assert_eq!(text(named(&list, "802-1x"), "identity"), "ana");
}
