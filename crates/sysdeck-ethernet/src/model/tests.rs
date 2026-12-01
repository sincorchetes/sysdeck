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
    }
}

fn names(links: &[Link]) -> Vec<&str> {
    links.iter().map(|l| l.name.as_str()).collect()
}

fn profile(interface: Option<&str>, path: &str) -> Profile {
    Profile {
        interface: interface.map(str::to_owned),
        path: path.into(),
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
    assert_eq!(profile_for("eth0", &profiles).as_deref(), Some("/p/eth0"));
    assert_eq!(profile_for("eth5", &profiles).as_deref(), Some("/p/any"));
    assert_eq!(profile_for("eth5", &profiles[1..2]), None);
    assert_eq!(profile_for("eth5", &[]), None);
}

#[test]
fn control_characters_are_replaced_and_the_length_is_bounded() {
    assert_eq!(clean("a\x1b[31mb\n"), "a?[31mb?");
    assert_eq!(clean(&"x".repeat(MAX_NAME + 9)).chars().count(), MAX_NAME);
}
