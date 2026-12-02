//! The keys that make bridges and VLANs.

use super::{
    tests::{candidate, press, ready, sent, typed},
    *,
};
use crate::model::{Base, LinkState, Member};

fn panel() -> VirtualPanel {
    ready(
        vec![link("br0")],
        vec![
            candidate("eth0", Base::Wired, false),
            candidate("eth1", Base::Wired, false),
            candidate("eth2", Base::Wired, true),
            candidate("br0", Base::Bridge, false),
        ],
    )
}

fn link(name: &str) -> Link {
    super::tests::link(name, Kind::Bridge, LinkState::Connected)
}

fn member(name: &str) -> Member {
    Member {
        name: name.into(),
        path: format!("/d/{name}"),
    }
}

#[test]
fn n_opens_the_bridge_form_with_the_wired_interfaces_that_are_free() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('n')]);
    assert!(panel.captures_text());
    let Some(Maker::Bridge { wired, .. }) = &panel.maker else {
        panic!("the bridge form");
    };
    let names: Vec<_> = wired.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(
        names,
        ["eth0", "eth1"],
        "not the one that is taken, nor the bridge"
    );
}

#[test]
fn with_no_free_wired_interface_it_says_so_and_opens_nothing() {
    let mut panel = ready(
        vec![link("br0")],
        vec![candidate("eth2", Base::Wired, true)],
    );
    press(&mut panel, &[KeyCode::Char('n')]);
    assert!(panel.maker.is_none() && panel.notice.is_some());
}

#[test]
fn a_filled_bridge_form_sends_it_after_a_yes() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('n')]);
    typed(&mut panel, "br1");
    // The spanning tree row, then the first interface, which is switched on.
    press(
        &mut panel,
        &[KeyCode::Tab, KeyCode::Tab, KeyCode::Char(' ')],
    );
    press(&mut panel, &[KeyCode::Enter, KeyCode::Char('y')]);
    assert!(panel.maker.is_none());
    let make = Command::CreateBridge {
        name: "br1".into(),
        stp: true,
        members: vec![member("eth0")],
    };
    assert_eq!(sent(&mut panel), [make]);
}

#[test]
fn the_spanning_tree_can_be_turned_off() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('n')]);
    typed(&mut panel, "br1");
    press(
        &mut panel,
        &[
            KeyCode::Tab,
            KeyCode::Char(' '),
            KeyCode::Tab,
            KeyCode::Char(' '),
        ],
    );
    press(&mut panel, &[KeyCode::Enter, KeyCode::Char('y')]);
    let commands = sent(&mut panel);
    assert!(matches!(
        &commands[..],
        [Command::CreateBridge { stp: false, .. }]
    ));
}

#[test]
fn escape_closes_the_form_and_sends_nothing() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('n'), KeyCode::Esc]);
    assert!(panel.maker.is_none() && sent(&mut panel).is_empty());
}

#[test]
fn a_name_takes_only_what_an_interface_name_can_have() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('n')]);
    typed(&mut panel, "a b/c\u{e9}-d_e.f");
    assert_eq!(panel.maker.as_ref().unwrap().form().typed(0), "abc-d_e.f");
    typed(&mut panel, &"x".repeat(30));
    assert_eq!(panel.maker.as_ref().unwrap().form().typed(0).len(), 15);
}

#[test]
fn v_opens_the_vlan_form_and_a_filled_one_sends_it_with_the_automatic_name() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('v')]);
    assert!(panel.captures_text());
    press(&mut panel, &[KeyCode::Tab]);
    typed(&mut panel, "20");
    press(&mut panel, &[KeyCode::Enter, KeyCode::Char('y')]);
    let make = Command::CreateVlan {
        name: "eth0.20".into(),
        parent: member("eth0"),
        id: 20,
    };
    assert_eq!(sent(&mut panel), [make]);
}

#[test]
fn the_vlan_can_be_on_another_interface_and_have_a_name_of_its_own() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('v'), KeyCode::Right]);
    press(&mut panel, &[KeyCode::Tab]);
    typed(&mut panel, "30");
    press(&mut panel, &[KeyCode::Tab]);
    typed(&mut panel, "lab");
    press(&mut panel, &[KeyCode::Enter, KeyCode::Char('y')]);
    let make = Command::CreateVlan {
        name: "lab".into(),
        parent: member("eth1"),
        id: 30,
    };
    assert_eq!(sent(&mut panel), [make]);
}

#[test]
fn a_vlan_id_that_does_not_exist_is_refused_in_the_form() {
    for id in ["", "0", "4095"] {
        let mut panel = panel();
        press(&mut panel, &[KeyCode::Char('v'), KeyCode::Tab]);
        typed(&mut panel, id);
        press(&mut panel, &[KeyCode::Enter]);
        assert!(
            panel.maker.is_some() && sent(&mut panel).is_empty(),
            "{id:?}"
        );
        assert_eq!(
            panel.maker.as_ref().unwrap().form().focus_row(),
            1,
            "{id:?}"
        );
    }
}

#[test]
fn a_vlan_cannot_be_made_on_what_is_taken_and_with_nothing_free_it_says_so() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('v')]);
    let Some(Maker::Vlan { parents, .. }) = &panel.maker else {
        panic!("the vlan form");
    };
    assert!(parents.iter().all(|m| m.name != "eth2"));
    let mut none = ready(vec![], vec![candidate("eth2", Base::Wired, true)]);
    press(&mut none, &[KeyCode::Char('v')]);
    assert!(none.maker.is_none() && none.notice.is_some());
}

#[test]
fn a_bridge_with_no_name_is_refused_in_the_form() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('n'), KeyCode::Enter]);
    assert!(panel.maker.is_some() && sent(&mut panel).is_empty());
    assert_eq!(panel.maker.as_ref().unwrap().form().focus_row(), 0);
}

#[test]
fn a_bridge_with_no_interface_chosen_is_refused_and_the_cursor_goes_to_them() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('n')]);
    typed(&mut panel, "br1");
    press(&mut panel, &[KeyCode::Enter]);
    assert_eq!(panel.maker.as_ref().unwrap().form().focus_row(), 2);
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn a_bridge_named_like_an_interface_that_exists_is_refused() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Char('n')]);
    typed(&mut panel, "eth0");
    press(
        &mut panel,
        &[KeyCode::Tab, KeyCode::Tab, KeyCode::Char(' ')],
    );
    press(&mut panel, &[KeyCode::Enter]);
    assert_eq!(
        panel.maker.as_ref().unwrap().form().focus_row(),
        0,
        "the name is in use"
    );
    assert!(sent(&mut panel).is_empty());
}
