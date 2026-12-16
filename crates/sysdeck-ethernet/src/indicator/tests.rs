use super::*;
use crate::model::tests::link;

fn snapshot(links: Vec<Link>) -> Snapshot {
    Snapshot { links }
}

fn pin_of(snapshot: &Snapshot, name: &str) -> Pin {
    let found = snapshot.links.iter().find(|l| l.name == name).unwrap();
    wire_of(found).pin
}

#[test]
fn a_machine_with_no_wired_interface_has_no_view() {
    assert_eq!(view_of(&snapshot(vec![])), None);
    let only_unusable = snapshot(vec![link("eth0", LinkState::Unavailable)]);
    assert_eq!(view_of(&only_unusable), None);
}

#[test]
fn a_bond_with_no_device_is_not_listed_and_a_wired_one_and_a_bond_are() {
    let mut saved = link("bond0", LinkState::Disconnected);
    saved.path = String::new();
    let mut bond = link("bond1", LinkState::Connected);
    bond.kind = LinkKind::Bond;
    let now = snapshot(vec![link("eth0", LinkState::Disconnected), saved, bond]);
    let names: Vec<_> = view_of(&now)
        .unwrap()
        .wires
        .into_iter()
        .map(|w| w.name)
        .collect();
    assert_eq!(names, ["eth0", "bond1"]);
}

#[test]
fn a_wire_says_whether_it_is_connected_has_a_cable_and_its_address() {
    let mut up = link("eth0", LinkState::Connected);
    up.addresses = vec!["192.168.1.5/24".into(), "10.0.0.2/8".into()];
    let mut unplugged = link("eth1", LinkState::Disconnected);
    unplugged.carrier = false;
    let wires = view_of(&snapshot(vec![up, unplugged])).unwrap().wires;
    assert!(wires[0].connected && wires[0].carrier);
    assert_eq!(wires[0].address.as_deref(), Some("192.168.1.5/24"));
    assert!(!wires[1].connected && !wires[1].carrier);
    assert_eq!(wires[1].address, None);
}

#[test]
fn at_most_a_few_wires_are_listed() {
    let many = (0..30)
        .map(|n| link(&format!("eth{n}"), LinkState::Disconnected))
        .collect();
    assert_eq!(view_of(&snapshot(many)).unwrap().wires.len(), MOST_WIRES);
}

#[test]
fn a_disconnected_wire_is_connected_with_its_profile_and_a_connected_one_is_taken_down() {
    let mut off = link("eth0", LinkState::Disconnected);
    off.profile = Some("/profile/1".into());
    let now = snapshot(vec![off, link("eth1", LinkState::Connected)]);
    assert!(matches!(
        plan(&now, &pin_of(&now, "eth0")),
        Ok(Command::Connect { profile: Some(p), name, .. }) if p == "/profile/1" && name == "eth0"
    ));
    assert!(matches!(
        plan(&now, &pin_of(&now, "eth1")),
        Ok(Command::Disconnect { interface }) if interface == "/nm/eth1"
    ));
}

#[test]
fn a_wire_that_changed_since_it_was_shown_is_left_alone() {
    let before = snapshot(vec![link("eth0", LinkState::Disconnected)]);
    let pin = pin_of(&before, "eth0");
    // It connected by itself meanwhile: connecting again would be taking it down.
    let up = snapshot(vec![link("eth0", LinkState::Connected)]);
    assert!(matches!(plan(&up, &pin), Err(Toggled::Changed)));
    // Gone.
    assert!(matches!(
        plan(&snapshot(vec![]), &pin),
        Err(Toggled::Changed)
    ));
    // The same place under another name, or with another profile.
    let renamed = snapshot(vec![Link {
        name: "other".into(),
        path: "/nm/eth0".into(),
        ..link("eth0", LinkState::Disconnected)
    }]);
    assert!(matches!(plan(&renamed, &pin), Err(Toggled::Changed)));
    let mut profiled = link("eth0", LinkState::Disconnected);
    profiled.profile = Some("/profile/2".into());
    assert!(matches!(
        plan(&snapshot(vec![profiled]), &pin),
        Err(Toggled::Changed)
    ));
}

#[test]
fn the_status_is_none_without_a_wire_and_connected_when_any_wire_is() {
    assert_eq!(status_of(&snapshot(vec![])), None);
    let unusable = snapshot(vec![link("eth0", LinkState::Unavailable)]);
    assert_eq!(status_of(&unusable), None);
    let down = snapshot(vec![link("eth0", LinkState::Disconnected)]);
    assert_eq!(status_of(&down), Some(Status { connected: false }));
    let mixed = snapshot(vec![
        link("eth0", LinkState::Disconnected),
        link("eth1", LinkState::Connected),
    ]);
    assert_eq!(status_of(&mixed), Some(Status { connected: true }));
}
