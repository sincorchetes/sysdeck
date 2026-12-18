use super::*;

pub(crate) fn link(name: &str, state: LinkState) -> Link {
    Link {
        path: format!("/nm/{name}"),
        name: name.into(),
        state,
        carrier: true,
        speed_mbps: Some(1000),
        mac: "AA:BB:CC:DD:EE:FF".into(),
        addresses: vec![],
        gateway: None,
        dns: vec![],
        addresses6: vec![],
        gateway6: None,
        dns6: vec![],
        profile: None,
        kind: LinkKind::Wired,
        members: vec![],
        bond_mode: None,
        master: None,
    }
}

fn names(links: &[Link]) -> Vec<&str> {
    links.iter().map(|l| l.name.as_str()).collect()
}

fn profile(interface: Option<&str>, path: &str) -> Profile {
    Profile {
        kind: ProfileKind::Wired,
        interface: interface.map(str::to_owned),
        path: path.into(),
        master: None,
        bond_mode: None,
        uuid: None,
    }
}

fn slave(interface: &str, master: &str) -> Profile {
    Profile {
        master: Some(master.into()),
        ..profile(Some(interface), &format!("/p/{interface}-slave"))
    }
}

fn bond(interface: &str, mode: &str) -> Profile {
    Profile {
        kind: ProfileKind::Bond,
        bond_mode: Some(mode.into()),
        uuid: None,
        ..profile(Some(interface), &format!("/p/{interface}"))
    }
}

#[test]
fn connected_interfaces_come_first_then_the_rest_by_name_ignoring_case() {
    let list = arrange(vec![
        link("eth2", LinkState::Disconnected),
        link("Eth1", LinkState::Disconnected),
        link("eth9", LinkState::Connected),
    ]);
    assert_eq!(names(&list), ["eth9", "Eth1", "eth2"]);
}

#[test]
fn the_list_is_cut_at_the_limit() {
    let many = (0..MAX_LINKS + 5)
        .map(|i| link(&format!("v{i:03}"), LinkState::Disconnected))
        .collect();
    assert_eq!(arrange(many).len(), MAX_LINKS);
}

#[test]
fn a_profile_tied_to_the_interface_wins_over_one_tied_to_none() {
    let profiles = [
        profile(None, "/p/any"),
        profile(Some("eth1"), "/p/other"),
        profile(Some("eth0"), "/p/eth0"),
    ];
    let find = |name| profile_for(name, LinkKind::Wired, &profiles);
    assert_eq!(find("eth0").as_deref(), Some("/p/eth0"));
    assert_eq!(find("eth5").as_deref(), Some("/p/any"));
    assert_eq!(profile_for("eth5", LinkKind::Wired, &profiles[1..2]), None);
    assert_eq!(profile_for("eth5", LinkKind::Wired, &[]), None);
}

#[test]
fn a_profile_that_makes_the_interface_a_member_of_a_bond_is_not_its_own() {
    let profiles = [slave("eth0", "bond0"), profile(Some("eth0"), "/p/own")];
    assert_eq!(
        profile_for("eth0", LinkKind::Wired, &profiles).as_deref(),
        Some("/p/own")
    );
    assert_eq!(profile_for("eth0", LinkKind::Wired, &profiles[..1]), None);
}

#[test]
fn a_bond_and_a_wired_interface_do_not_share_profiles() {
    let profiles = [bond("bond0", "802.3ad"), profile(None, "/p/any")];
    assert_eq!(
        profile_for("bond0", LinkKind::Bond, &profiles).as_deref(),
        Some("/p/bond0")
    );
    assert_eq!(
        profile_for("bond1", LinkKind::Bond, &profiles),
        None,
        "no loose bond profile"
    );
    assert_eq!(
        profile_for("bond0", LinkKind::Wired, &profiles).as_deref(),
        Some("/p/any")
    );
}

#[test]
fn the_bond_of_a_member_and_the_mode_of_a_bond_come_from_the_profiles() {
    let profiles = [bond("bond0", "active-backup"), slave("eth0", "bond0")];
    assert_eq!(master_of("eth0", &profiles).as_deref(), Some("bond0"));
    assert_eq!(master_of("eth1", &profiles), None);
    assert_eq!(master_of("bond0", &profiles), None);
    assert_eq!(
        mode_of("bond0", &profiles).as_deref(),
        Some("active-backup")
    );
    assert_eq!(mode_of("eth0", &profiles), None);
}

#[test]
fn control_characters_are_replaced_and_the_length_is_bounded() {
    assert_eq!(clean("a\x1b[31mb\n"), "a?[31mb?");
    assert_eq!(clean(&"x".repeat(MAX_NAME + 9)).chars().count(), MAX_NAME);
}
