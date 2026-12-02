use super::*;

fn profile() -> GsmProfile {
    GsmProfile {
        name: "Orange".into(),
        apn: "orange.es".into(),
        username: "orange".into(),
        password: Some("secret".into()),
        pin: Some("1234".into()),
        home_only: true,
        number: String::new(),
    }
}

fn check(change: fn(&mut GsmProfile)) -> Result<(), Invalid> {
    let mut p = profile();
    change(&mut p);
    validate(&p)
}

#[test]
fn an_apn_is_dotted_labels_and_a_pin_is_four_to_eight_digits() {
    for good in ["", "internet", "orange.es", "a-b_c.d:e"] {
        assert!(is_apn(good), "{good}");
    }
    for bad in ["has space", "a/b", "n\u{e9}", &"a".repeat(MAX_APN + 1)] {
        assert!(!is_apn(bad), "{bad:?}");
    }
    for good in ["1234", "12345678"] {
        assert!(is_pin(good), "{good}");
    }
    for bad in ["", "123", "123456789", "12a4", "12 4"] {
        assert!(!is_pin(bad), "{bad:?}");
    }
    assert!(is_number("*99#") && is_number("+34600") && is_number(""));
    assert!(!is_number("99 99") && !is_number(&"9".repeat(MAX_NUMBER + 1)));
}

#[test]
fn a_good_profile_passes_and_each_fault_is_told_apart() {
    assert_eq!(validate(&profile()), Ok(()));
    assert_eq!(check(|p| p.name.clear()), Err(Invalid::Name));
    assert_eq!(check(|p| p.name = "a\u{1b}".into()), Err(Invalid::Name));
    assert_eq!(check(|p| p.apn = "bad apn".into()), Err(Invalid::Apn));
    assert_eq!(
        check(|p| p.username = "a\nb".into()),
        Err(Invalid::Username)
    );
    assert_eq!(
        check(|p| p.password = Some("x\u{7}".into())),
        Err(Invalid::Password)
    );
    assert_eq!(check(|p| p.pin = Some("12".into())), Err(Invalid::Pin));
    assert_eq!(check(|p| p.number = "no".into()), Err(Invalid::Number));
    assert_eq!(check(|p| p.pin = None), Ok(()), "no PIN is fine");
    assert_eq!(
        check(|p| p.apn.clear()),
        Ok(()),
        "an empty APN is left to the operator"
    );
}

#[test]
fn what_is_shown_of_a_profile_never_has_its_password_or_pin() {
    let shown = format!("{:?}", profile());
    assert!(
        !shown.contains("secret") && !shown.contains("1234"),
        "{shown}"
    );
}

#[test]
fn a_new_profile_is_a_gsm_connection_that_takes_addresses_and_never_starts_by_itself() {
    let settings = new_settings(&profile());
    let text_of = |section: &str, key: &str| {
        settings[section][key]
            .downcast_ref::<&str>()
            .unwrap()
            .to_owned()
    };
    assert_eq!(text_of("connection", "type"), "gsm");
    assert_eq!(text_of("connection", "id"), "Orange");
    let auto: bool = settings["connection"]["autoconnect"]
        .downcast_ref()
        .unwrap();
    assert!(!auto);
    assert_eq!(text_of("ipv4", "method"), "auto");
    assert_eq!(text_of("gsm", "apn"), "orange.es");
    assert_eq!(text_of("gsm", "username"), "orange");
    assert_eq!(text_of("gsm", "password"), "secret");
    assert_eq!(text_of("gsm", "pin"), "1234");
    let flags: u32 = settings["gsm"]["password-flags"].downcast_ref().unwrap();
    assert_eq!(flags, 0, "kept in the profile");
    assert!(
        !settings["gsm"].contains_key("number"),
        "empty means the default"
    );
}

#[test]
fn what_is_read_back_has_everything_but_the_secrets() {
    let read = read_profile(&new_settings(&profile())).unwrap();
    assert_eq!(
        read,
        GsmProfile {
            password: None,
            pin: None,
            ..profile()
        }
    );
}

#[test]
fn editing_keeps_the_secrets_it_has_when_none_is_given_and_replaces_them_when_given() {
    let mut settings = new_settings(&profile());
    let edit = GsmProfile {
        name: "Orange 2".into(),
        apn: "other".into(),
        password: None,
        pin: None,
        number: "*98#".into(),
        username: String::new(),
        ..profile()
    };
    write_gsm(&mut settings, &edit);
    let gsm = &settings["gsm"];
    assert_eq!(
        gsm["password"].downcast_ref::<&str>().unwrap(),
        "secret",
        "kept"
    );
    assert_eq!(gsm["pin"].downcast_ref::<&str>().unwrap(), "1234", "kept");
    assert_eq!(gsm["apn"].downcast_ref::<&str>().unwrap(), "other");
    assert!(!gsm.contains_key("username"), "an empty user is taken out");
    assert_eq!(gsm["number"].downcast_ref::<&str>().unwrap(), "*98#");
    assert_eq!(
        settings["connection"]["id"].downcast_ref::<&str>().unwrap(),
        "Orange 2"
    );
    let replace = GsmProfile {
        password: Some("new".into()),
        pin: Some("0000".into()),
        ..edit
    };
    write_gsm(&mut settings, &replace);
    assert_eq!(
        settings["gsm"]["password"].downcast_ref::<&str>().unwrap(),
        "new"
    );
    assert_eq!(
        settings["gsm"]["pin"].downcast_ref::<&str>().unwrap(),
        "0000"
    );
}

#[test]
fn a_profile_that_is_not_gsm_is_not_read() {
    let mut settings = new_settings(&profile());
    settings
        .get_mut("connection")
        .unwrap()
        .insert("type".into(), owned(Variant::from("vpn".to_owned())));
    assert_eq!(read_profile(&settings), None);
}
