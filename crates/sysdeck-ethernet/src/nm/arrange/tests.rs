use super::*;
use crate::model::{LinkState, tests::link};

fn bond(name: &str, mode: &str) -> Profile {
    Profile {
        kind: ProfileKind::Bond,
        interface: Some(name.into()),
        path: format!("/p/{name}"),
        master: None,
        bond_mode: Some(mode.into()),
        uuid: None,
    }
}

fn member(interface: &str, master: &str) -> Profile {
    Profile {
        kind: ProfileKind::Wired,
        interface: Some(interface.into()),
        path: format!("/p/{interface}"),
        master: Some(master.into()),
        bond_mode: None,
        uuid: None,
    }
}

#[test]
fn a_saved_bond_with_no_device_is_a_link_with_its_mode_and_members() {
    let profiles = [
        bond("bond1", "802.3ad"),
        member("eth0", "bond1"),
        member("eth2", "bond9"),
    ];
    let found = saved_bonds(&[], &profiles);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "bond1");
    assert_eq!(found[0].kind, LinkKind::Bond);
    assert_eq!(found[0].members, ["eth0"]);
    assert_eq!(found[0].bond_mode.as_deref(), Some("802.3ad"));
    assert_eq!(found[0].profile.as_deref(), Some("/p/bond1"));
    assert!(found[0].path.is_empty(), "there is no device to point to");
}

#[test]
fn a_bond_that_has_a_device_is_not_listed_twice() {
    let device = link("bond1", LinkState::Connected);
    assert!(saved_bonds(&[device], &[bond("bond1", "802.3ad")]).is_empty());
}

#[test]
fn a_profile_that_is_not_a_bond_or_has_no_interface_is_no_bond() {
    let nameless = Profile {
        interface: None,
        ..bond("x", "802.3ad")
    };
    assert!(saved_bonds(&[], &[nameless, member("eth0", "bond1")]).is_empty());
}

#[test]
fn the_members_listed_are_bounded() {
    let mut profiles = vec![bond("bond1", "802.3ad")];
    profiles.extend((0..100).map(|i| member(&format!("e{i}"), "bond1")));
    assert_eq!(saved_bonds(&[], &profiles)[0].members.len(), MAX_LINKS);
}
