use super::*;

pub(crate) fn vpn(name: &str, state: VpnState) -> Vpn {
    Vpn {
        profile: format!("/p/{name}"),
        name: name.into(),
        kind: Kind::OpenVpn,
        state,
        active: (state != VpnState::Inactive).then(|| format!("/a/{name}")),
        addresses: vec![],
        uuid: Some(format!("uuid-{name}")),
    }
}

fn names(vpns: &[Vpn]) -> Vec<&str> {
    vpns.iter().map(|v| v.name.as_str()).collect()
}

#[test]
fn connected_vpns_come_first_then_the_ones_changing_then_the_rest_by_name() {
    let list = arrange(vec![
        vpn("zeta", VpnState::Inactive),
        vpn("Alpha", VpnState::Inactive),
        vpn("mid", VpnState::Connecting),
        vpn("late", VpnState::Disconnecting),
        vpn("work", VpnState::Connected),
    ]);
    assert_eq!(names(&list), ["work", "late", "mid", "Alpha", "zeta"]);
}

#[test]
fn two_profiles_with_the_same_name_keep_a_stable_order() {
    let mut first = vpn("same", VpnState::Inactive);
    first.profile = "/p/1".into();
    let mut second = vpn("same", VpnState::Inactive);
    second.profile = "/p/2".into();
    let list = arrange(vec![second.clone(), first.clone()]);
    assert_eq!(list, [first, second]);
}

#[test]
fn the_list_is_cut_at_the_limit() {
    let many = (0..MAX_VPNS + 5)
        .map(|i| vpn(&format!("v{i:03}"), VpnState::Inactive))
        .collect();
    assert_eq!(arrange(many).len(), MAX_VPNS);
}

#[test]
fn control_characters_are_replaced_and_the_length_is_bounded() {
    assert_eq!(clean("a\x1b[31mb\n"), "a?[31mb?");
    assert_eq!(clean(&"x".repeat(MAX_NAME + 9)).chars().count(), MAX_NAME);
}
