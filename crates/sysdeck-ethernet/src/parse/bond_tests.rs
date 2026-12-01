//! Reading bonds: the device, its slaves and the profiles of a bond and of its members.

use super::{
    tests::{device, props, value, wired},
    *,
};

fn bond_device() -> Properties {
    props(vec![
        ("DeviceType", value(10_u32)),
        ("State", value(100_u32)),
        ("Interface", value("bond0")),
    ])
}

#[test]
fn a_bond_is_a_link_of_its_own_kind_without_a_speed() {
    let found = link(
        "/d/9",
        &bond_device(),
        &props(vec![("Carrier", value(true))]),
    )
    .unwrap();
    assert_eq!(found.kind, LinkKind::Bond);
    assert_eq!(found.name, "bond0");
    assert!(found.carrier && found.speed_mbps.is_none());
    assert_eq!(
        link("/d/1", &device(1, 100), &wired(true, 1)).unwrap().kind,
        LinkKind::Wired
    );
}

#[test]
fn the_interfaces_in_a_bond_are_its_slaves_cut_at_the_limit() {
    let list: Vec<ObjectPath> = (0..50)
        .map(|i| ObjectPath::try_from(format!("/d/{i}")).unwrap())
        .collect();
    let bond = props(vec![("Slaves", value(list)), ("Other", value(3_u32))]);
    assert_eq!(slaves(&bond).len(), MAX_LINKS);
    assert_eq!(slaves(&bond)[0], "/d/0");
    assert!(slaves(&props(vec![("Slaves", value(3_u32))])).is_empty());
    assert!(slaves(&props(vec![])).is_empty());
}

fn bond_profile(options: &[(&str, &str)]) -> Settings {
    let options: HashMap<String, String> = options
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    Settings::from([
        (
            "connection".to_owned(),
            props(vec![
                ("type", value("bond")),
                ("interface-name", value("bond0")),
            ]),
        ),
        ("bond".to_owned(), props(vec![("options", value(options))])),
    ])
}

#[test]
fn a_bond_profile_has_its_interface_and_its_mode() {
    let found = profile(
        "/p/1",
        &bond_profile(&[("mode", "802.3ad"), ("miimon", "100")]),
    )
    .unwrap();
    assert_eq!(found.kind, ProfileKind::Bond);
    assert_eq!(found.interface.as_deref(), Some("bond0"));
    assert_eq!(found.bond_mode.as_deref(), Some("802.3ad"));
    assert_eq!(found.master, None);
    let without = profile("/p/1", &bond_profile(&[])).unwrap();
    assert_eq!(without.bond_mode, None);
}

#[test]
fn a_wired_profile_that_makes_a_member_names_the_bond_only_if_it_says_it_is_one() {
    let member = |slave_type: Option<&str>| {
        let mut connection = vec![
            ("type", value("802-3-ethernet")),
            ("interface-name", value("eth1")),
            ("master", value("bond0")),
        ];
        if let Some(kind) = slave_type {
            connection.push(("slave-type", value(kind)));
        }
        Settings::from([("connection".to_owned(), props(connection))])
    };
    let found = profile("/p/2", &member(Some("bond"))).unwrap();
    assert_eq!(
        (found.kind, found.master.as_deref()),
        (ProfileKind::Wired, Some("bond0"))
    );
    assert_eq!(profile("/p/2", &member(Some("team"))).unwrap().master, None);
    assert_eq!(profile("/p/2", &member(None)).unwrap().master, None);
}
