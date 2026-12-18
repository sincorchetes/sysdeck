use super::*;
use crate::model::Kind;

fn vpn(name: &str, state: VpnState) -> Vpn {
    Vpn {
        profile: format!("/profile/{name}"),
        name: name.to_owned(),
        kind: Kind::WireGuard,
        state,
        active: matches!(state, VpnState::Connected | VpnState::Connecting)
            .then(|| format!("/active/{name}")),
        addresses: vec![],
        uuid: None,
    }
}

fn snapshot(vpns: Vec<Vpn>) -> Snapshot {
    Snapshot {
        vpns,
        keyring_open: false,
    }
}

fn pin_of(snapshot: &Snapshot, name: &str) -> Pin {
    entry_of(snapshot.vpns.iter().find(|v| v.name == name).unwrap()).pin
}

#[test]
fn with_no_vpn_saved_there_is_no_view() {
    assert_eq!(view_of(&snapshot(vec![])), None);
}

#[test]
fn a_vpn_that_is_up_or_coming_up_counts_as_up_and_one_that_is_changing_is_busy() {
    let now = snapshot(vec![
        vpn("a", VpnState::Connected),
        vpn("b", VpnState::Connecting),
        vpn("c", VpnState::Disconnecting),
        vpn("d", VpnState::Inactive),
    ]);
    let flags: Vec<_> = view_of(&now)
        .unwrap()
        .vpns
        .iter()
        .map(|e| (e.up, e.busy))
        .collect();
    assert_eq!(
        flags,
        [(true, false), (true, true), (false, true), (false, false)]
    );
}

#[test]
fn at_most_a_dozen_are_listed() {
    let many = (0..40)
        .map(|n| vpn(&format!("v{n}"), VpnState::Inactive))
        .collect();
    assert_eq!(view_of(&snapshot(many)).unwrap().vpns.len(), MOST_VPNS);
}

#[test]
fn a_vpn_that_is_down_is_connected_and_one_that_is_up_is_taken_down_by_its_connection() {
    let now = snapshot(vec![
        vpn("home", VpnState::Inactive),
        vpn("work", VpnState::Connected),
    ]);
    assert!(matches!(
        plan(&now, &pin_of(&now, "home")),
        Ok(Command::Connect { profile }) if profile == "/profile/home"
    ));
    assert!(matches!(
        plan(&now, &pin_of(&now, "work")),
        Ok(Command::Disconnect { active }) if active == "/active/work"
    ));
}

#[test]
fn a_vpn_that_changed_since_it_was_shown_is_left_alone() {
    let before = snapshot(vec![vpn("home", VpnState::Inactive)]);
    let pin = pin_of(&before, "home");
    // It came up by itself: connecting it again would be taking it down.
    let up = snapshot(vec![vpn("home", VpnState::Connected)]);
    assert!(matches!(plan(&up, &pin), Err(Toggled::Changed)));
    // Deleted, or another profile saved under the same place with another name.
    assert!(matches!(
        plan(&snapshot(vec![]), &pin),
        Err(Toggled::Changed)
    ));
    let renamed = snapshot(vec![Vpn {
        name: "other".into(),
        profile: "/profile/home".into(),
        ..vpn("home", VpnState::Inactive)
    }]);
    assert!(matches!(plan(&renamed, &pin), Err(Toggled::Changed)));
}

#[test]
fn one_that_is_up_but_has_no_connection_to_take_down_is_not_touched() {
    let before = snapshot(vec![vpn("work", VpnState::Connected)]);
    let pin = pin_of(&before, "work");
    let mut odd = before.clone();
    odd.vpns[0].active = None;
    assert!(matches!(plan(&odd, &pin), Err(Toggled::Changed)));
}
