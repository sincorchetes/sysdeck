use zbus::Variant;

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

fn device(kind: u32, state: u32, name: &str) -> Properties {
    props(vec![
        ("DeviceType", value(kind)),
        ("State", value(state)),
        ("Interface", value(name)),
    ])
}

fn object(p: &str) -> OwnedVariant {
    value(ObjectPath::try_from(p.to_owned()).unwrap())
}

#[test]
fn a_bridge_and_a_vlan_are_virtual_interfaces_and_nothing_else_is() {
    assert_eq!(kind(&device(13, 100, "br0")), Some(Kind::Bridge));
    assert_eq!(kind(&device(11, 100, "eth0.10")), Some(Kind::Vlan));
    for other in [1, 2, 10, 14, 0] {
        assert_eq!(kind(&device(other, 100, "x")), None, "{other}");
    }
    assert_eq!(kind(&props(vec![])), None);
}

#[test]
fn a_link_is_read_with_its_name_state_address_and_vlan_id() {
    let specific = props(vec![
        ("HwAddress", value("AA:BB:CC:DD:EE:FF")),
        ("VlanId", value(10_u32)),
    ]);
    let found = link("/d/1", &device(11, 100, "eth0.10"), &specific).unwrap();
    assert_eq!((found.name.as_str(), found.kind), ("eth0.10", Kind::Vlan));
    assert_eq!(found.state, LinkState::Connected);
    assert_eq!(
        (found.mac.as_str(), found.vlan_id),
        ("AA:BB:CC:DD:EE:FF", Some(10))
    );
}

#[test]
fn the_state_follows_the_codes_of_networkmanager() {
    for (code, expected) in [
        (30, LinkState::Disconnected),
        (50, LinkState::Connecting),
        (100, LinkState::Connected),
        (120, LinkState::Disconnected),
        (10, LinkState::Unavailable),
        (999, LinkState::Unavailable),
    ] {
        let found = link("/d", &device(13, code, "br0"), &Properties::new()).unwrap();
        assert_eq!(found.state, expected, "{code}");
    }
}

#[test]
fn names_are_cleaned() {
    let found = link("/d", &device(13, 100, "b\u{1b}r"), &Properties::new()).unwrap();
    assert_eq!(found.name, "b?r");
}

#[test]
fn wired_bond_and_bridge_interfaces_can_be_made_of_and_others_cannot() {
    for (code, base) in [(1, Base::Wired), (10, Base::Bond), (13, Base::Bridge)] {
        let found = candidate("/d/1", &device(code, 100, "x0")).unwrap();
        assert_eq!((found.base, found.taken), (base, false));
        assert_eq!(found.member.name, "x0");
    }
    assert_eq!(candidate("/d/1", &device(2, 100, "wlan0")), None);
    assert_eq!(candidate("/d/1", &device(1, 100, "")), None, "no name");
}

#[test]
fn the_members_of_a_bridge_are_the_paths_it_lists_cut_at_the_limit() {
    let list: Vec<ObjectPath> = (0..MAX_SLAVES + 5)
        .map(|n| ObjectPath::try_from(format!("/d/{n}")).unwrap())
        .collect();
    let found = slaves(&props(vec![("Slaves", value(list))]));
    assert_eq!(found.len(), MAX_SLAVES);
    assert!(slaves(&props(vec![])).is_empty());
}

#[test]
fn the_ip_configuration_is_where_the_device_points_or_nowhere() {
    let with = props(vec![("Ip4Config", object("/ip/1"))]);
    assert_eq!(ip_config_path(&with, "Ip4Config"), "/ip/1");
    let none = props(vec![("Ip4Config", object("/"))]);
    assert_eq!(ip_config_path(&none, "Ip4Config"), "");
    assert_eq!(ip_config_path(&props(vec![]), "Ip4Config"), "");
}

fn settings(kind: &str, interface: &str) -> Settings {
    Settings::from([(
        "connection".to_owned(),
        props(vec![
            ("type", value(kind)),
            ("interface-name", value(interface)),
            ("id", value("my id")),
        ]),
    )])
}

#[test]
fn a_saved_bridge_or_vlan_is_a_profile_and_others_are_not() {
    let bridge = profile("/p/1", &settings("bridge", "br0")).unwrap();
    assert_eq!(
        (bridge.kind, bridge.interface.as_str()),
        (Kind::Bridge, "br0")
    );
    let mut vlan = settings("vlan", "eth0.10");
    vlan.insert(
        "vlan".into(),
        props(vec![("parent", value("eth0")), ("id", value(10_u32))]),
    );
    let vlan = profile("/p/2", &vlan).unwrap();
    assert_eq!(
        (vlan.parent.as_deref(), vlan.vlan_id),
        (Some("eth0"), Some(10))
    );
    assert_eq!(profile("/p/3", &settings("802-3-ethernet", "eth0")), None);
    assert_eq!(profile("/p/4", &settings("bridge", "")), None);
}

#[test]
fn the_master_and_the_name_of_a_profile_are_read() {
    let mut member = settings("802-3-ethernet", "eth0");
    member
        .get_mut("connection")
        .unwrap()
        .insert("master".into(), value("br0"));
    assert_eq!(master(&member).as_deref(), Some("br0"));
    assert_eq!(master(&settings("bridge", "br0")), None);
}

#[test]
fn a_profile_that_makes_an_interface_a_member_of_a_bridge_is_found() {
    let member = |slave_type: &str| {
        let mut s = settings("802-3-ethernet", "eth0");
        let connection = s.get_mut("connection").unwrap();
        connection.insert("master".into(), value("br0"));
        connection.insert("slave-type".into(), value(slave_type));
        s
    };
    let found = member_profile("/p/9", &member("bridge")).unwrap();
    assert_eq!(
        (found.master.as_str(), found.interface.as_deref()),
        ("br0", Some("eth0"))
    );
    assert_eq!(
        member_profile("/p/9", &member("bond")),
        None,
        "a bond's member is not ours"
    );
    assert_eq!(member_profile("/p/9", &settings("bridge", "br0")), None);
}

#[test]
fn a_tunnel_is_of_the_kind_its_mode_says_and_one_of_another_kind_is_left_out() {
    let tunnel = |mode: u32| {
        link(
            "/d/1",
            &device(17, 100, "tun0"),
            &props(vec![
                ("Mode", value(mode)),
                ("Local", value("10.0.0.1")),
                ("Remote", value("10.0.0.2")),
            ]),
        )
    };
    let gre = tunnel(2).unwrap();
    assert_eq!(
        (gre.kind, gre.local.as_str(), gre.remote.as_str()),
        (Kind::Gre, "10.0.0.1", "10.0.0.2")
    );
    assert_eq!(tunnel(1).unwrap().kind, Kind::Ipip);
    assert!(tunnel(3).is_none(), "SIT is not ours");
    assert!(
        link("/d/1", &device(17, 100, "tun0"), &Properties::new()).is_none(),
        "no mode, no kind"
    );
}

#[test]
fn a_vxlan_is_read_with_its_id_and_its_group() {
    let specific = props(vec![
        ("Id", value(10_u32)),
        ("Group", value("239.1.1.1")),
        ("Local", value("10.0.0.1")),
    ]);
    let found = link("/d/1", &device(19, 100, "vx0"), &specific).unwrap();
    assert_eq!((found.kind, found.vlan_id), (Kind::Vxlan, Some(10)));
    assert_eq!(
        (found.remote.as_str(), found.local.as_str()),
        ("239.1.1.1", "10.0.0.1")
    );
}

#[test]
fn a_saved_tunnel_or_vxlan_is_a_profile_of_its_kind() {
    let with = |kind: &str, section: &str, pairs: Vec<(&str, OwnedVariant)>| {
        let mut s = settings(kind, "tun0");
        s.insert(section.to_owned(), props(pairs));
        s
    };
    let gre = with(
        "ip-tunnel",
        "ip-tunnel",
        vec![
            ("mode", value(2_u32)),
            ("local", value("10.0.0.1")),
            ("remote", value("10.0.0.2")),
            ("parent", value("eth0")),
        ],
    );
    let found = profile("/p/1", &gre).unwrap();
    assert_eq!(
        (found.kind, found.local.as_str(), found.remote.as_str()),
        (Kind::Gre, "10.0.0.1", "10.0.0.2")
    );
    assert_eq!(found.parent.as_deref(), Some("eth0"));
    let ipip = with("ip-tunnel", "ip-tunnel", vec![("mode", value(1_u32))]);
    assert_eq!(profile("/p/2", &ipip).unwrap().kind, Kind::Ipip);
    let sit = with("ip-tunnel", "ip-tunnel", vec![("mode", value(3_u32))]);
    assert_eq!(profile("/p/3", &sit), None);
    let vxlan = with(
        "vxlan",
        "vxlan",
        vec![("id", value(42_u32)), ("remote", value("239.1.1.1"))],
    );
    let found = profile("/p/4", &vxlan).unwrap();
    assert_eq!(
        (found.kind, found.vlan_id, found.remote.as_str()),
        (Kind::Vxlan, Some(42), "239.1.1.1")
    );
}
