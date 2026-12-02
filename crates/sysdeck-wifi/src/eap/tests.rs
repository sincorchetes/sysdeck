use super::*;

fn peap() -> Eap {
    let mut eap = Eap::new(Method::Peap);
    eap.identity = "ana".into();
    eap.password = Secret::login("hunter2");
    eap
}

fn tls() -> Eap {
    let mut eap = Eap::new(Method::Tls);
    eap.identity = "ana".into();
    eap.client_certificate = "/etc/ssl/ana.pem".into();
    eap.private_key = "/etc/ssl/ana.key".into();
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
    eap.password = Secret::login("x");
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
    assert_eq!(validate(&eap), Err(Invalid::Password));
    eap.password = Secret::login("x");
    assert_eq!(validate(&eap), Ok(()));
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
    assert!(Secret::login(&"x".repeat(MAX_TEXT + 1)).is_none());
    let mut eap = peap();
    eap.domain_suffix = "x\u{1b}".into();
    assert_eq!(validate(&eap), Err(Invalid::Domain));
    let mut eap = peap();
    eap.anonymous_identity = "x\u{1b}".into();
    assert_eq!(validate(&eap), Err(Invalid::Anonymous));
}
