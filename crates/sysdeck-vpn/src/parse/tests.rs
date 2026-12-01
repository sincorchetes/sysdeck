use zbus::Variant;

use super::*;

pub(crate) fn value<'a, T>(v: T) -> OwnedVariant
where
    Variant<'a>: From<T>,
{
    Variant::from(v).try_to_owned().unwrap()
}

pub(crate) fn props(list: Vec<(&str, OwnedVariant)>) -> Properties {
    list.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

fn settings(kind: &str, id: &str, service: Option<&str>) -> Settings {
    let mut settings = Settings::from([(
        "connection".to_owned(),
        props(vec![("type", value(kind)), ("id", value(id))]),
    )]);
    if let Some(service) = service {
        settings.insert("vpn".into(), props(vec![("service-type", value(service))]));
    }
    settings
}

#[test]
fn an_openvpn_profile_is_known_by_its_plugin() {
    let found = profile(
        "/p/1",
        &settings(
            "vpn",
            "work",
            Some("org.freedesktop.NetworkManager.openvpn"),
        ),
    )
    .unwrap();
    assert_eq!((found.name.as_str(), found.kind), ("work", Kind::OpenVpn));
    assert_eq!(found.state, VpnState::Inactive);
    assert_eq!(found.active, None);
}

#[test]
fn a_wireguard_profile_has_no_plugin() {
    let found = profile("/p/2", &settings("wireguard", "home", None)).unwrap();
    assert_eq!(found.kind, Kind::WireGuard);
}

#[test]
fn a_vpn_of_another_plugin_is_named_by_it_cleaned() {
    let other = |service| {
        profile("/p/3", &settings("vpn", "x", Some(service)))
            .unwrap()
            .kind
    };
    assert_eq!(
        other("org.freedesktop.NetworkManager.strongswan"),
        Kind::Other("strongswan".into())
    );
    assert_eq!(
        other("evil\x1b[2J"),
        Kind::Other("evil\u{1b}[2J".replace('\u{1b}', "?"))
    );
    assert_eq!(other(""), Kind::Other(String::new()));
}

#[test]
fn a_vpn_profile_without_its_vpn_section_is_left_out() {
    assert_eq!(profile("/p/4", &settings("vpn", "broken", None)), None);
}

#[test]
fn profiles_that_are_not_vpns_are_left_out() {
    for kind in ["802-3-ethernet", "802-11-wireless", "bond", "bluetooth"] {
        assert_eq!(profile("/p/5", &settings(kind, "x", None)), None, "{kind}");
    }
    assert_eq!(profile("/p/5", &Settings::new()), None);
}

#[test]
fn the_name_is_cleaned_bounded_and_falls_back_to_the_path() {
    let named = profile("/p/6", &settings("wireguard", "a\x1bb", None)).unwrap();
    assert_eq!(named.name, "a?b");
    let long = profile("/p/6", &settings("wireguard", &"x".repeat(200), None)).unwrap();
    assert_eq!(long.name.chars().count(), crate::model::MAX_NAME);
    let unnamed = profile("/p/6", &settings("wireguard", "", None)).unwrap();
    assert_eq!(unnamed.name, "/p/6");
}

fn connection(kind: &str, state: u32) -> Properties {
    props(vec![
        ("Type", value(kind)),
        ("State", value(state)),
        ("Connection", value(ObjectPath::try_from("/p/1").unwrap())),
    ])
}

#[test]
fn an_active_vpn_says_which_profile_it_is_of_and_its_state() {
    for (code, expected) in [
        (0, VpnState::Inactive),
        (1, VpnState::Connecting),
        (2, VpnState::Connected),
        (3, VpnState::Disconnecting),
        (4, VpnState::Inactive),
        (99, VpnState::Inactive),
    ] {
        let found = active("/a/1", &connection("vpn", code)).unwrap();
        assert_eq!(
            found,
            ("/p/1".to_owned(), "/a/1".to_owned(), expected),
            "{code}"
        );
    }
    assert!(active("/a/1", &connection("wireguard", 2)).is_some());
}

#[test]
fn an_active_connection_that_is_not_a_vpn_or_is_incomplete_is_left_out() {
    assert_eq!(active("/a/1", &connection("802-3-ethernet", 2)), None);
    let no_profile = props(vec![("Type", value("vpn")), ("State", value(2_u32))]);
    assert_eq!(active("/a/1", &no_profile), None);
    let no_state = props(vec![
        ("Type", value("vpn")),
        ("Connection", value(ObjectPath::try_from("/p/1").unwrap())),
    ]);
    assert_eq!(active("/a/1", &no_state), None);
    assert_eq!(active("/a/1", &props(vec![])), None);
}

#[test]
fn lists_of_paths_are_cut_at_the_limit_and_a_wrong_type_gives_none() {
    let list: Vec<ObjectPath> = (0..5)
        .map(|i| ObjectPath::try_from(format!("/a/{i}")).unwrap())
        .collect();
    let properties = props(vec![
        ("ActiveConnections", value(list)),
        ("Other", value(3_u32)),
    ]);
    assert_eq!(
        paths(&properties, "ActiveConnections", 3),
        ["/a/0", "/a/1", "/a/2"]
    );
    assert!(paths(&properties, "Other", 3).is_empty());
    assert!(paths(&properties, "Missing", 3).is_empty());
}
