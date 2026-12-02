//! The profile of a network that logs in, on its own and against the fake NetworkManager.

use super::{enterprise::sections, security::Section, *};
use crate::{
    eap::{Eap, Inner, Method},
    fake::{Fake, HOME_WEAK, WLAN},
};

fn peap() -> Eap {
    let mut eap = Eap::new(Method::Peap);
    eap.identity = "ana".into();
    eap.password = Secret::login("hunter2");
    eap
}

fn tls() -> Eap {
    let mut eap = Eap::new(Method::Tls);
    eap.identity = "ana".into();
    eap.client_certificate = "/etc/ana.pem".into();
    eap.private_key = "/etc/ana.key".into();
    eap.key_password = Secret::login("unlock");
    eap.ca_certificate = "/etc/ca.pem".into();
    eap
}

fn named<'a>(list: &'a [(&'static str, Section)], name: &str) -> &'a Section {
    &list.iter().find(|(n, _)| *n == name).expect(name).1
}

fn text<'a>(section: &'a Section, key: &str) -> &'a str {
    (&section[key]).try_into().unwrap()
}

fn flag(section: &Section, key: &str) -> bool {
    (&section[key]).try_into().unwrap()
}

fn path_of(section: &Section, key: &str) -> String {
    let array: zbus::Array = section[key].downcast_ref().unwrap();
    let bytes: Vec<u8> = array.iter().map(|b| b.downcast_ref().unwrap()).collect();
    assert_eq!(bytes.last(), Some(&0), "a file is a URI ending in NUL");
    String::from_utf8(bytes[..bytes.len() - 1].to_vec()).unwrap()
}

#[test]
fn a_peap_login_names_the_method_the_inner_one_and_keeps_the_password_in_the_profile() {
    let list = sections(Security::Enterprise, &peap()).unwrap();
    assert_eq!(
        text(named(&list, "802-11-wireless-security"), "key-mgmt"),
        "wpa-eap"
    );
    let login = named(&list, "802-1x");
    let eap: zbus::Array = login["eap"].downcast_ref().unwrap();
    assert_eq!(eap.len(), 1);
    assert_eq!(text(login, "identity"), "ana");
    assert_eq!(text(login, "phase2-auth"), Inner::MsChapV2.nm_name());
    assert_eq!(text(login, "password"), "hunter2");
    let flags: u32 = (&login["password-flags"]).try_into().unwrap();
    assert_eq!(flags, 0);
}

#[test]
fn without_a_ca_file_the_system_certificates_are_used_and_never_none_at_all() {
    let list = sections(Security::Enterprise, &peap()).unwrap();
    let login = named(&list, "802-1x");
    assert!(flag(login, "system-ca-certs"));
    assert!(!login.contains_key("ca-cert"));
    let mut with_ca = peap();
    with_ca.ca_certificate = "/etc/ca.pem".into();
    with_ca.domain_suffix = "corp.example.org".into();
    let list = sections(Security::Enterprise, &with_ca).unwrap();
    let login = named(&list, "802-1x");
    assert_eq!(path_of(login, "ca-cert"), "file:///etc/ca.pem");
    assert!(!login.contains_key("system-ca-certs"));
    assert_eq!(text(login, "domain-suffix-match"), "corp.example.org");
}

#[test]
fn a_certificate_login_points_at_the_files_and_has_no_password() {
    let list = sections(Security::Enterprise, &tls()).unwrap();
    let login = named(&list, "802-1x");
    assert_eq!(path_of(login, "client-cert"), "file:///etc/ana.pem");
    assert_eq!(path_of(login, "private-key"), "file:///etc/ana.key");
    assert_eq!(text(login, "private-key-password"), "unlock");
    assert!(!login.contains_key("password") && !login.contains_key("phase2-auth"));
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
