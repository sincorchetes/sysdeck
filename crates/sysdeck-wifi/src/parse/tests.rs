use zbus::{ObjectPath, Variant};

use super::*;

fn value<'a, T>(v: T) -> OwnedVariant
where
    Variant<'a>: From<T>,
{
    Variant::from(v).try_to_owned().unwrap()
}

fn props(list: Vec<(&str, OwnedVariant)>) -> Properties {
    list.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

fn access_point(ssid: &[u8], strength: u8, flags: (u32, u32, u32)) -> Properties {
    props(vec![
        ("Ssid", value(ssid.to_vec())),
        ("Strength", value(strength)),
        ("Flags", value(flags.0)),
        ("WpaFlags", value(flags.1)),
        ("RsnFlags", value(flags.2)),
        ("Frequency", value(5180_u32)),
    ])
}

fn device(kind: u32, state: u32) -> Properties {
    props(vec![
        ("DeviceType", value(kind)),
        ("State", value(state)),
        ("Interface", value("wlan0")),
    ])
}

#[test]
fn a_wifi_interface_is_read_with_its_name_and_state() {
    let found = interface("/d/1", &device(2, 100)).unwrap();
    assert_eq!(found.path, "/d/1");
    assert_eq!(found.name, "wlan0");
    assert_eq!(found.state, LinkState::Connected);
}

#[test]
fn an_interface_that_is_not_wifi_is_left_out() {
    assert_eq!(interface("/d/1", &device(1, 100)), None);
    assert_eq!(interface("/d/1", &props(vec![])), None);
}

#[test]
fn the_codes_of_the_state_fall_into_four_groups() {
    for (code, state) in [
        (10, LinkState::Unavailable),
        (20, LinkState::Unavailable),
        (30, LinkState::Disconnected),
        (40, LinkState::Connecting),
        (90, LinkState::Connecting),
        (100, LinkState::Connected),
        (110, LinkState::Disconnected),
        (120, LinkState::Disconnected),
        (999, LinkState::Unavailable),
    ] {
        assert_eq!(link_state(code), state, "code {code}");
    }
}

#[test]
fn the_radio_is_on_or_off_in_software_and_in_hardware() {
    let on = props(vec![
        ("WirelessEnabled", value(true)),
        ("WirelessHardwareEnabled", value(false)),
    ]);
    assert_eq!(radio(&on), (true, false));
    assert_eq!(radio(&props(vec![])), (false, false));
}

#[test]
fn an_access_point_becomes_a_network() {
    let ap = access_point(b"home", 72, (1, 0, KEY_MGMT_PSK));
    let found = network("/ap/1", &ap, "/ap/1").unwrap();
    assert_eq!(found.ssid, "home");
    assert_eq!(found.strength, 72);
    assert_eq!(found.security, Security::Wpa2);
    assert_eq!(found.frequency_mhz, 5180);
    assert!(found.active);
    assert!(!network("/ap/1", &ap, "/ap/2").unwrap().active);
    assert!(!network("/ap/1", &ap, "").unwrap().active);
}

#[test]
fn a_hidden_network_is_left_out() {
    assert_eq!(
        network("/ap/1", &access_point(b"", 50, (0, 0, 0)), ""),
        None
    );
}

#[test]
fn the_name_is_cleaned_and_the_strength_bounded() {
    let ap = access_point(b"a\x1bb", 250, (0, 0, 0));
    let found = network("/ap/1", &ap, "").unwrap();
    assert_eq!(found.ssid, "a?b");
    assert_eq!(found.strength, 100);
}

#[test]
fn the_security_comes_from_the_strongest_scheme_announced() {
    let cases = [
        ((0, 0, 0), Security::Open),
        ((1, 0, 0), Security::Wep),
        ((1, KEY_MGMT_PSK, 0), Security::Wpa),
        ((1, KEY_MGMT_PSK, KEY_MGMT_PSK), Security::Wpa2),
        ((1, 0, KEY_MGMT_PSK | KEY_MGMT_SAE), Security::Wpa3),
        ((1, 0, KEY_MGMT_802_1X), Security::Enterprise),
        ((1, KEY_MGMT_802_1X, KEY_MGMT_SAE), Security::Enterprise),
        (
            (1, 0, KEY_MGMT_SUITE_B_192 | KEY_MGMT_802_1X),
            Security::Wpa3Enterprise,
        ),
        ((1, 0, KEY_MGMT_OWE), Security::Owe),
        ((1, 0, KEY_MGMT_OWE_TM), Security::Owe),
    ];
    for ((flags, wpa, rsn), expected) in cases {
        assert_eq!(security(flags, wpa, rsn), expected, "{flags} {wpa} {rsn}");
    }
}

#[test]
fn lists_of_paths_are_cut_at_the_limit_and_a_wrong_type_gives_none() {
    let list: Vec<ObjectPath> = (0..5)
        .map(|i| ObjectPath::try_from(format!("/ap/{i}")).unwrap())
        .collect();
    let properties = props(vec![("AccessPoints", value(list)), ("Other", value(3_u32))]);
    assert_eq!(
        paths(&properties, "AccessPoints", 3),
        ["/ap/0", "/ap/1", "/ap/2"]
    );
    assert!(paths(&properties, "Other", 3).is_empty());
    assert!(paths(&properties, "Missing", 3).is_empty());
}

#[test]
fn the_active_access_point_is_its_path_or_nothing() {
    let path = ObjectPath::try_from("/ap/9").unwrap();
    let with = props(vec![("ActiveAccessPoint", value(path))]);
    assert_eq!(active_access_point(&with), "/ap/9");
    assert_eq!(active_access_point(&props(vec![])), "");
}

#[test]
fn the_snapshot_carries_the_radio_the_interface_and_the_arranged_networks() {
    let radio = props(vec![
        ("WirelessEnabled", value(true)),
        ("WirelessHardwareEnabled", value(true)),
    ]);
    let weak = network("/ap/1", &access_point(b"a", 10, (0, 0, 0)), "").unwrap();
    let strong = network("/ap/2", &access_point(b"b", 80, (0, 0, 0)), "").unwrap();
    let got = snapshot(&radio, None, vec![weak, strong], &HashMap::new());
    assert!(got.enabled && got.hardware_enabled);
    assert_eq!(got.interface, None);
    assert_eq!(got.networks[0].ssid, "b");
}

#[test]
fn a_network_with_a_saved_profile_carries_its_path() {
    let net = |ssid: &str| network("/ap/1", &access_point(ssid.as_bytes(), 50, (0, 0, 0)), "");
    let saved = Saved {
        path: "/p/1".into(),
        uuid: Some("u-1".into()),
    };
    let profiles = HashMap::from([("home".to_owned(), saved)]);
    let got = snapshot(
        &props(vec![]),
        None,
        vec![net("home").unwrap(), net("other").unwrap()],
        &profiles,
    );
    let saved: Vec<_> = got.networks.iter().map(|n| n.saved.as_deref()).collect();
    assert_eq!(saved, [Some("/p/1"), None]);
    let uuids: Vec<_> = got
        .networks
        .iter()
        .map(|n| n.saved_uuid.as_deref())
        .collect();
    assert_eq!(uuids, [Some("u-1"), None]);
}

fn settings(kind: &str, ssid: &[u8]) -> Settings {
    HashMap::from([
        ("connection".to_owned(), props(vec![("type", value(kind))])),
        (
            "802-11-wireless".to_owned(),
            props(vec![("ssid", value(ssid.to_vec()))]),
        ),
    ])
}

#[test]
fn a_wifi_profile_is_known_by_its_name_and_path() {
    let found = profile("/p/1", &settings("802-11-wireless", b"home"));
    let saved = Saved {
        path: "/p/1".into(),
        uuid: None,
    };
    assert_eq!(found, Some(("home".to_owned(), saved)));
}

#[test]
fn the_uuid_of_a_profile_is_read_from_its_connection() {
    let mut with_uuid = settings("802-11-wireless", b"home");
    with_uuid
        .get_mut("connection")
        .unwrap()
        .insert("uuid".to_owned(), value("u-9"));
    assert_eq!(profile_uuid(&with_uuid).as_deref(), Some("u-9"));
    assert_eq!(
        profile("/p/1", &with_uuid).unwrap().1.uuid.as_deref(),
        Some("u-9")
    );
    assert_eq!(profile_uuid(&settings("802-11-wireless", b"home")), None);
    assert_eq!(profile_uuid(&Settings::new()), None);
}

#[test]
fn a_profile_that_is_not_wifi_or_has_no_name_is_left_out() {
    assert_eq!(profile("/p/1", &settings("802-3-ethernet", b"home")), None);
    assert_eq!(profile("/p/1", &settings("802-11-wireless", b"")), None);
    assert_eq!(profile("/p/1", &Settings::new()), None);
}

#[test]
fn connectivity_is_read_from_the_manager_and_unknown_when_it_says_nothing_sensible() {
    for (code, expected) in [
        (0, Connectivity::Unknown),
        (1, Connectivity::None),
        (2, Connectivity::Portal),
        (3, Connectivity::Limited),
        (4, Connectivity::Full),
        (99, Connectivity::Unknown),
    ] {
        let manager = props(vec![("Connectivity", value(code as u32))]);
        assert_eq!(connectivity(&manager), expected, "{code}");
    }
    assert_eq!(connectivity(&props(vec![])), Connectivity::Unknown);
}

#[test]
fn only_a_connection_with_the_name_of_the_hotspot_and_up_is_the_hotspot() {
    let active = |id: &str, state: u32| props(vec![("Id", value(id)), ("State", value(state))]);
    assert!(is_hotspot(&active("sysdeck Hotspot", 2)));
    assert!(
        !is_hotspot(&active("sysdeck Hotspot", 1)),
        "still coming up"
    );
    assert!(!is_hotspot(&active("home", 2)));
    assert!(!is_hotspot(&props(vec![])));
}

#[test]
fn the_profile_of_a_hotspot_is_not_a_saved_network_to_join() {
    let settings = |mode: &str| {
        let section = |pairs: Vec<(&str, OwnedVariant)>| props(pairs);
        Settings::from([
            (
                "connection".to_owned(),
                section(vec![("type", value("802-11-wireless")), ("id", value("x"))]),
            ),
            (
                "802-11-wireless".to_owned(),
                section(vec![
                    ("ssid", value(b"lab".to_vec())),
                    ("mode", value(mode)),
                ]),
            ),
        ])
    };
    assert!(profile("/p/1", &settings("infrastructure")).is_some());
    assert_eq!(profile("/p/1", &settings("ap")), None);
    assert_eq!(profile_id(&settings("ap")), Some("x"));
}
