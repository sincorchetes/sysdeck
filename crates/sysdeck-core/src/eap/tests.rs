use zbus::Variant;

use super::*;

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
    eap.client_certificate = "/etc/ssl/ana.pem".into();
    eap.private_key = "/etc/ssl/ana.key".into();
    eap.domain_suffix = "corp.example.org".into();
    eap
}

#[test]
fn a_login_with_a_name_and_a_password_is_valid_and_starts_with_the_usual_inner_method() {
    assert_eq!(peap().inner, Some(Inner::MsChapV2));
    assert_eq!(validate(&peap()), Ok(()));
    assert_eq!(Eap::new(Method::Ttls).inner, Some(Inner::MsChapV2));
    assert_eq!(Eap::new(Method::Tls).inner, None);
}

#[test]
fn what_is_missing_is_told_apart() {
    let mut eap = peap();
    eap.identity.clear();
    assert_eq!(validate(&eap), Err(Invalid::Identity));
    let mut eap = peap();
    eap.password = None;
    assert_eq!(validate(&eap), Err(Invalid::Password));
    let mut eap = peap();
    eap.inner = None;
    assert_eq!(validate(&eap), Err(Invalid::Inner));
}

#[test]
fn an_inner_method_the_outer_one_does_not_carry_is_refused() {
    let mut eap = peap();
    eap.inner = Some(Inner::Pap);
    assert_eq!(validate(&eap), Err(Invalid::Inner));
    let mut eap = Eap::new(Method::Ttls);
    eap.identity = "ana".into();
    eap.password = Password::new("x");
    eap.domain_suffix = "corp.example.org".into();
    eap.inner = Some(Inner::Pap);
    assert_eq!(validate(&eap), Ok(()));
    let mut eap = tls();
    eap.inner = Some(Inner::Gtc);
    assert_eq!(validate(&eap), Err(Invalid::Inner));
}

#[test]
fn a_certificate_login_needs_both_files_and_no_password() {
    assert_eq!(validate(&tls()), Ok(()));
    let mut eap = tls();
    eap.client_certificate.clear();
    assert_eq!(validate(&eap), Err(Invalid::ClientCert));
    let mut eap = tls();
    eap.private_key = "relative.key".into();
    assert_eq!(validate(&eap), Err(Invalid::PrivateKey));
}

#[test]
fn pwd_logs_in_with_a_password_and_no_inner_method() {
    let mut eap = Eap::new(Method::Pwd);
    eap.identity = "ana".into();
    eap.domain_suffix = "corp.example.org".into();
    assert_eq!(validate(&eap), Err(Invalid::Password));
    eap.password = Password::new("x");
    assert_eq!(validate(&eap), Ok(()));
}

#[test]
fn with_the_certificates_of_the_system_the_domain_is_needed_and_with_a_ca_file_it_is_not() {
    for mut eap in [peap(), tls()] {
        eap.domain_suffix.clear();
        assert_eq!(validate(&eap), Err(Invalid::NoDomain));
        assert_eq!(login_values(&eap), Err(Invalid::NoDomain));
        eap.ca_certificate = "/etc/ca.pem".into();
        assert_eq!(validate(&eap), Ok(()));
        eap.ca_certificate.clear();
        eap.domain_suffix = "example.org".into();
        assert_eq!(validate(&eap), Ok(()));
    }
    // A domain that is not clean is told as such, not as missing.
    let mut eap = peap();
    eap.domain_suffix = "\u{7}".into();
    assert_eq!(validate(&eap), Err(Invalid::Domain));
}

#[test]
fn a_file_is_an_absolute_path_with_no_dots_or_control_characters() {
    assert!(is_path("/etc/ssl/ca.pem"));
    for bad in [
        "",
        "ca.pem",
        "~/ca.pem",
        "/etc/../ca.pem",
        "/etc/\u{1b}ca",
        "/a\nb",
    ] {
        assert!(!is_path(bad), "{bad:?}");
    }
    assert!(is_path(&format!("/{}", "a".repeat(MAX_PATH - 1))));
    assert!(!is_path(&format!("/{}", "a".repeat(MAX_PATH))));
    let mut eap = peap();
    eap.ca_certificate = "ca.pem".into();
    assert_eq!(validate(&eap), Err(Invalid::CaPath));
    eap.ca_certificate = "/etc/ca.pem".into();
    assert_eq!(validate(&eap), Ok(()));
}

#[test]
fn text_and_secrets_are_bounded_and_clean() {
    assert!(is_text(""));
    assert!(is_text("domain.example.org"));
    assert!(!is_text("a\u{7}"));
    assert!(!is_text(&"x".repeat(MAX_TEXT + 1)));
    assert!(!is_secret(""));
    assert!(is_secret("pa ss\u{e9}"));
    assert!(Password::new(&"x".repeat(MAX_TEXT + 1)).is_none());
    let mut eap = peap();
    eap.domain_suffix = "x\u{1b}".into();
    assert_eq!(validate(&eap), Err(Invalid::Domain));
    let mut eap = peap();
    eap.anonymous_identity = "x\u{1b}".into();
    assert_eq!(validate(&eap), Err(Invalid::Anonymous));
}

fn value<'a>(values: &'a [(&'static str, Variant<'static>)], key: &str) -> &'a Variant<'static> {
    &values.iter().find(|(k, _)| *k == key).expect(key).1
}

fn text_of<'a>(values: &'a [(&'static str, Variant<'static>)], key: &str) -> &'a str {
    value(values, key).try_into().unwrap()
}

fn has(values: &[(&'static str, Variant<'static>)], key: &str) -> bool {
    values.iter().any(|(k, _)| *k == key)
}

fn path_of(values: &[(&'static str, Variant<'static>)], key: &str) -> String {
    let array: zbus::Array = value(values, key).downcast_ref().unwrap();
    let bytes: Vec<u8> = array.iter().map(|b| b.downcast_ref().unwrap()).collect();
    assert_eq!(bytes.last(), Some(&0), "a file is a URI ending in NUL");
    String::from_utf8(bytes[..bytes.len() - 1].to_vec()).unwrap()
}

#[test]
fn a_peap_login_names_the_method_the_inner_one_and_keeps_the_password_in_the_profile() {
    let values = login_values(&peap()).unwrap();
    let eap: zbus::Array = value(&values, "eap").downcast_ref().unwrap();
    assert_eq!(eap.len(), 1);
    assert_eq!(text_of(&values, "identity"), "ana");
    assert_eq!(text_of(&values, "phase2-auth"), "mschapv2");
    assert_eq!(text_of(&values, "password"), "hunter2");
    let flags: u32 = value(&values, "password-flags").try_into().unwrap();
    assert_eq!(flags, 0);
}

#[test]
fn without_a_ca_file_the_system_certificates_are_used_and_never_none_at_all() {
    let values = login_values(&peap()).unwrap();
    assert!(has(&values, "system-ca-certs") && !has(&values, "ca-cert"));
    let mut with_ca = peap();
    with_ca.ca_certificate = "/etc/ca.pem".into();
    with_ca.domain_suffix = "corp.example.org".into();
    let values = login_values(&with_ca).unwrap();
    assert_eq!(path_of(&values, "ca-cert"), "file:///etc/ca.pem");
    assert!(!has(&values, "system-ca-certs"));
    assert_eq!(text_of(&values, "domain-suffix-match"), "corp.example.org");
}

#[test]
fn a_certificate_login_points_at_the_files_and_has_no_password() {
    let mut eap = tls();
    eap.key_password = Password::new("unlock");
    let values = login_values(&eap).unwrap();
    assert_eq!(path_of(&values, "client-cert"), "file:///etc/ssl/ana.pem");
    assert_eq!(path_of(&values, "private-key"), "file:///etc/ssl/ana.key");
    assert_eq!(text_of(&values, "private-key-password"), "unlock");
    assert!(!has(&values, "password") && !has(&values, "phase2-auth"));
}

#[test]
fn a_login_that_does_not_pass_the_checks_gives_no_values() {
    let mut eap = peap();
    eap.password = None;
    assert_eq!(login_values(&eap), Err(Invalid::Password));
    let mut eap = tls();
    eap.private_key = "../key".into();
    assert_eq!(login_values(&eap), Err(Invalid::PrivateKey));
}

#[test]
fn a_password_never_shows_in_debug() {
    let shown = format!("{:?}", peap());
    assert!(!shown.contains("hunter2"), "{shown}");
    assert!(shown.contains("Password(..)"), "{shown}");
}

#[test]
fn each_method_has_the_name_networkmanager_knows() {
    let names: Vec<&str> = Method::ALL.iter().map(|m| m.nm_name()).collect();
    assert_eq!(names, ["peap", "ttls", "tls", "pwd"]);
}

#[test]
fn an_anonymous_identity_is_sent_only_when_there_is_one() {
    assert!(!has(&login_values(&peap()).unwrap(), "anonymous-identity"));
    let mut eap = peap();
    eap.anonymous_identity = "anonymous@corp".into();
    let values = login_values(&eap).unwrap();
    assert_eq!(text_of(&values, "anonymous-identity"), "anonymous@corp");
}

/// S-15 of the audit of 2026-12-30: the domain says whose the network is, so one label (`org`)
/// says nothing, and the bundle of the system given as "the file of the authority" is the trust of
/// the system and needs a domain as it does.
#[test]
fn a_domain_is_a_name_of_two_labels_and_the_bundle_of_the_system_needs_one() {
    for good in ["example.org", "corp.example.org", "a-1.b2.example"] {
        assert!(is_domain(good), "{good}");
    }
    let long_label = format!("{}.org", "a".repeat(64));
    for bad in [
        "org",
        "",
        ".org",
        "example..org",
        "-a.org",
        "a-.org",
        "a b.org",
        "a;b.org",
    ] {
        assert!(!is_domain(bad), "{bad:?}");
    }
    assert!(!is_domain(&long_label));
    assert!(is_domain(&format!("{}.org", "a".repeat(63))));
    let mut eap = peap();
    eap.domain_suffix = "org".into();
    assert_eq!(validate(&eap), Err(Invalid::Domain));
    for bundle in [
        "/etc/ssl/certs/ca-certificates.crt",
        "/etc/pki/tls/certs/ca-bundle.crt",
    ] {
        let mut eap = peap();
        eap.domain_suffix.clear();
        eap.ca_certificate = bundle.into();
        assert_eq!(validate(&eap), Err(Invalid::NoDomain), "{bundle}");
        eap.domain_suffix = "corp.example.org".into();
        assert_eq!(validate(&eap), Ok(()));
    }
}

/// The bundle of the system written another way, or the file a distribution's link points at.
#[test]
fn the_bundle_of_the_system_is_known_however_its_path_is_written() {
    for bundle in [
        "/etc/ssl//cert.pem",
        "/etc/ssl/./certs/ca-certificates.crt",
        "/etc/ca-certificates/extracted/tls-ca-bundle.pem",
        "/var/lib/ca-certificates/ca-bundle.pem",
        "/etc/static/ssl/certs/ca-certificates.crt",
    ] {
        let mut eap = peap();
        eap.domain_suffix.clear();
        eap.ca_certificate = bundle.into();
        assert_eq!(validate(&eap), Err(Invalid::NoDomain), "{bundle}");
    }
    let mut eap = peap();
    eap.domain_suffix.clear();
    eap.ca_certificate = "/etc/ssl/corp/cert.pem".into();
    assert_eq!(validate(&eap), Ok(()), "a file of its own");
}

#[test]
fn only_a_plain_name_of_a_user_makes_a_profile_theirs() {
    for name in ["ana", "ana.b", "a_1-x"] {
        assert!(plain_user(name), "{name}");
    }
    let long = "a".repeat(65);
    for name in ["", "ana,user:bob", "ana bob", "ána", long.as_str()] {
        assert!(!plain_user(name), "{name}");
    }
    assert!(plain_user(&"a".repeat(64)));
    assert_eq!(of_user("ana"), ["user:ana"]);
    let named = |root, name: Option<&str>| user_named(root, name.map(str::to_owned));
    assert_eq!(named(false, Some("ana")).as_deref(), Some("ana"));
    assert_eq!(
        named(true, Some("ana")),
        None,
        "root has no login of a person"
    );
    assert_eq!(named(false, Some("ana bob")), None);
    assert_eq!(named(false, None), None);
}
