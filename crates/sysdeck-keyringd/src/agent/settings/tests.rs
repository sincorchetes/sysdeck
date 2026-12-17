use std::collections::HashMap;

use zbus::Variant;

use super::*;

fn owned<'a, T>(value: T) -> OwnedVariant
where
    Variant<'a>: From<T>,
{
    Variant::from(value).try_to_owned().unwrap()
}

fn section(pairs: Vec<(&str, OwnedVariant)>) -> HashMap<String, OwnedVariant> {
    pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

fn connection(uuid: &str, id: &str) -> Settings {
    HashMap::from([(
        "connection".to_owned(),
        section(vec![("uuid", owned(uuid)), ("id", owned(id))]),
    )])
}

const UUID: &str = "0f7c4d2e-1111-4222-8333-444455556666";

#[test]
fn the_uuid_is_read_when_it_is_one_and_in_lowercase() {
    assert_eq!(uuid_of(&connection(UUID, "x")).as_deref(), Some(UUID));
    let upper = UUID.to_ascii_uppercase();
    assert_eq!(uuid_of(&connection(&upper, "x")).as_deref(), Some(UUID));
    for bad in ["", "not a uuid", "../etc", &"a".repeat(65)] {
        assert_eq!(uuid_of(&connection(bad, "x")), None, "{bad:?}");
    }
    assert_eq!(uuid_of(&HashMap::new()), None);
    assert_eq!(
        uuid_of(&connection(&"a".repeat(64), "x")).map(|u| u.len()),
        Some(64)
    );
}

#[test]
fn the_name_is_cleaned_and_cut() {
    assert_eq!(name_of(&connection(UUID, "home\u{1b}wifi")), "home?wifi");
    assert_eq!(
        name_of(&connection(UUID, &"n".repeat(200))).chars().count(),
        64
    );
    assert_eq!(name_of(&HashMap::new()), "");
}

fn with_wifi(psk: &str) -> Settings {
    let mut all = connection(UUID, "home");
    all.insert(
        "802-11-wireless-security".to_owned(),
        section(vec![("psk", owned(psk)), ("key-mgmt", owned("wpa-psk"))]),
    );
    all
}

#[test]
fn the_secrets_of_a_wifi_are_taken_and_what_is_not_a_secret_is_left() {
    let found = collect(&with_wifi("correct horse"));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, "802-11-wireless-security");
    assert_eq!(found[0].1.len(), 1);
    assert_eq!(found[0].1["psk"].as_str(), "correct horse");
}

#[test]
fn an_empty_secret_or_one_too_long_is_not_taken() {
    assert!(collect(&with_wifi("")).is_empty());
    assert!(collect(&with_wifi(&"a".repeat(MAX_VALUE + 1))).is_empty());
    assert_eq!(collect(&with_wifi(&"a".repeat(MAX_VALUE))).len(), 1);
}

#[test]
fn a_section_that_is_not_kept_here_is_ignored() {
    let mut all = connection(UUID, "x");
    all.insert("ipv4".to_owned(), section(vec![("password", owned("x"))]));
    all.insert("gsm".to_owned(), section(vec![("password", owned("x"))]));
    assert!(collect(&all).is_empty());
}

#[test]
fn the_secrets_of_a_vpn_are_a_map_and_their_names_are_checked() {
    let map = HashMap::from([
        ("password".to_owned(), "p".to_owned()),
        ("Bad Name".to_owned(), "x".to_owned()),
        ("cert-pass".to_owned(), String::new()),
        ("otp".to_owned(), "123456".to_owned()),
    ]);
    let mut all = connection(UUID, "work");
    all.insert("vpn".to_owned(), section(vec![("secrets", owned(map))]));
    let found = collect(&all);
    assert_eq!(found.len(), 1);
    let names: Vec<&str> = found[0].1.keys().map(String::as_str).collect();
    assert_eq!(names, ["otp", "password"]);
}

#[test]
fn a_vpn_with_a_hundred_secrets_keeps_a_bounded_number() {
    let map: HashMap<String, String> = (0..100)
        .map(|n| (format!("s{n:03}"), "x".to_owned()))
        .collect();
    let mut all = connection(UUID, "work");
    all.insert("vpn".to_owned(), section(vec![("secrets", owned(map))]));
    assert_eq!(collect(&all)[0].1.len(), MAX_KEPT);
}

#[test]
fn what_is_kept_comes_back_whole_and_nothing_else_does() {
    let mut secrets = Secrets::new();
    secrets.insert("psk".into(), Zeroizing::new("correct horse".into()));
    secrets.insert("password".into(), Zeroizing::new("p\"q\\r".into()));
    let text = keep(&secrets);
    assert_eq!(unkeep(&text), secrets);
    assert!(unkeep("not json").is_empty());
    assert!(unkeep("[1,2]").is_empty());
    assert!(unkeep("").is_empty());
}

#[test]
fn what_comes_back_is_bounded_again() {
    let long = "a".repeat(MAX_VALUE + 1);
    let text = format!(r#"{{"psk":"ok","Bad Name":"x","long":"{long}"}}"#);
    let back = unkeep(&text);
    assert_eq!(back.keys().map(String::as_str).collect::<Vec<_>>(), ["psk"]);
    let many: BTreeMap<String, String> =
        (0..100).map(|n| (format!("s{n:03}"), "x".into())).collect();
    let text = serde_json::to_string(&many).unwrap();
    assert_eq!(unkeep(&text).len(), MAX_KEPT);
}
