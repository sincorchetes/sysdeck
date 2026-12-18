//! The keys that make and delete bonds, and how a bond is connected.

use super::{tests::unopened, *};
use crate::{
    model::{LinkKind, Member, Profile, ProfileKind, tests::link},
    nm::Command,
};

fn bond(name: &str, state: LinkState) -> Link {
    Link {
        kind: LinkKind::Bond,
        carrier: false,
        members: vec!["eth1".into()],
        bond_mode: Some("active-backup".into()),
        profile: Some(format!("/p/{name}")),
        ..link(name, state)
    }
}

fn member_of(name: &str, master: &str) -> Link {
    Link {
        master: Some(master.into()),
        ..link(name, LinkState::Disconnected)
    }
}

fn press(panel: &mut EthernetPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

fn sent(panel: &mut EthernetPanel) -> Vec<Command> {
    let mut receiver = panel.waiting.take().expect("the job has not taken them");
    std::iter::from_fn(|| receiver.try_recv().ok()).collect()
}

fn names(panel: &EthernetPanel) -> Vec<&str> {
    let form = panel.bond_form.as_ref().expect("the form is open");
    form.members.iter().map(|(m, _)| m.name.as_str()).collect()
}

#[test]
fn b_opens_the_form_with_the_wired_interfaces_that_are_free() {
    let ghost = Link {
        path: String::new(),
        ..link("eth9", LinkState::Disconnected)
    };
    let mut panel = unopened(vec![
        link("eth0", LinkState::Connected),
        member_of("eth1", "bond0"),
        bond("bond0", LinkState::Connected),
        ghost,
        link("eth2", LinkState::Disconnected),
    ]);
    press(&mut panel, KeyCode::Char('b'));
    assert_eq!(
        names(&panel),
        ["eth0", "eth2"],
        "not a member, a bond or a saved one"
    );
    assert!(panel.captures_text());
}

#[test]
fn without_a_free_interface_it_says_so_and_opens_nothing() {
    let mut panel = unopened(vec![
        member_of("eth1", "bond0"),
        bond("bond0", LinkState::Connected),
    ]);
    press(&mut panel, KeyCode::Char('b'));
    assert!(panel.bond_form.is_none());
    assert!(
        panel
            .notice
            .as_deref()
            .unwrap()
            .contains("no wired interface free")
    );
}

#[test]
fn a_confirmed_form_sends_the_bond_to_be_made_and_closes() {
    let mut panel = unopened(vec![
        link("eth0", LinkState::Connected),
        link("eth2", LinkState::Disconnected),
    ]);
    press(&mut panel, KeyCode::Char('b'));
    for key in [
        KeyCode::Tab,
        KeyCode::Tab,
        KeyCode::Char(' '),
        KeyCode::Enter,
        KeyCode::Char('y'),
    ] {
        press(&mut panel, key);
    }
    assert!(panel.bond_form.is_none() && !panel.captures_text());
    let expected = Command::CreateBond {
        name: "bond0".into(),
        mode: "active-backup".into(),
        members: vec![Member {
            name: "eth0".into(),
            path: "/nm/eth0".into(),
        }],
    };
    assert_eq!(sent(&mut panel), [expected]);
    assert_eq!(panel.pending, 1);
}

#[test]
fn escape_closes_the_form_and_sends_nothing() {
    let mut panel = unopened(vec![link("eth0", LinkState::Connected)]);
    press(&mut panel, KeyCode::Char('b'));
    press(&mut panel, KeyCode::Esc);
    assert!(panel.bond_form.is_none());
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn while_the_form_is_open_the_keys_are_for_it_and_not_for_the_list() {
    let mut panel = unopened(vec![link("eth0", LinkState::Connected)]);
    press(&mut panel, KeyCode::Char('b'));
    for key in ['d', 'x', 'e', 'j'] {
        press(&mut panel, KeyCode::Char(key));
    }
    assert!(sent(&mut panel).is_empty());
    assert!(panel.deleting.is_none());
}

#[test]
fn x_asks_before_deleting_a_bond_and_only_y_confirms() {
    let mut panel = unopened(vec![bond("bond0", LinkState::Connected)]);
    press(&mut panel, KeyCode::Char('x'));
    assert_eq!(panel.deleting.as_deref(), Some("bond0"));
    assert!(panel.captures_text());
    press(&mut panel, KeyCode::Char('n'));
    assert!(panel.deleting.is_none() && sent(&mut panel).is_empty());

    let mut again = unopened(vec![bond("bond0", LinkState::Connected)]);
    press(&mut again, KeyCode::Char('x'));
    press(&mut again, KeyCode::Char('y'));
    assert_eq!(
        sent(&mut again),
        [Command::DeleteBond {
            name: "bond0".into()
        }]
    );
}

#[test]
fn x_on_an_interface_that_is_not_a_bond_deletes_nothing() {
    let mut panel = unopened(vec![link("eth0", LinkState::Connected)]);
    press(&mut panel, KeyCode::Char('x'));
    assert!(panel.deleting.is_none());
}

#[test]
fn a_bond_that_is_down_is_connected_even_without_a_cable_of_its_own() {
    let mut panel = unopened(vec![bond("bond0", LinkState::Disconnected)]);
    press(&mut panel, KeyCode::Enter);
    let connect = Command::Connect {
        interface: "/nm/bond0".into(),
        name: "bond0".into(),
        profile: Some("/p/bond0".into()),
    };
    assert_eq!(sent(&mut panel), [connect]);
}

#[test]
fn a_saved_bond_with_no_device_is_connected_with_no_device() {
    let profile = Profile {
        kind: ProfileKind::Bond,
        interface: Some("bond0".into()),
        path: "/p/bond0".into(),
        master: None,
        bond_mode: Some("802.3ad".into()),
        uuid: None,
    };
    let saved = Link::saved_bond("bond0", &profile, vec!["eth1".into()]);
    let mut panel = unopened(vec![saved]);
    press(&mut panel, KeyCode::Enter);
    let commands = sent(&mut panel);
    let [
        Command::Connect {
            interface, profile, ..
        },
    ] = commands.as_slice()
    else {
        panic!("expected one connection");
    };
    assert_eq!(
        (interface.as_str(), profile.as_deref()),
        ("", Some("/p/bond0"))
    );
}

#[test]
fn a_bond_that_is_up_is_not_connected_again() {
    let mut panel = unopened(vec![bond("bond0", LinkState::Connected)]);
    press(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn the_settings_of_a_member_are_the_bonds_so_it_is_not_edited() {
    let mut member = member_of("eth1", "bond0");
    member.profile = Some("/p/slave".into());
    let mut panel = unopened(vec![member]);
    press(&mut panel, KeyCode::Char('e'));
    assert!(sent(&mut panel).is_empty());
    assert!(panel.notice.as_deref().unwrap().contains("part of bond0"));
}

#[test]
fn the_bond_form_is_drawn_over_the_panel() {
    use ratatui::{Terminal, backend::TestBackend};
    let mut panel = unopened(vec![link("eth0", LinkState::Connected)]);
    press(&mut panel, KeyCode::Char('b'));
    let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    let text: String = (0..24)
        .flat_map(|y| (0..100).map(move |x| (x, y)))
        .map(|(x, y)| buffer[(x, y)].symbol().to_owned())
        .collect();
    assert!(text.contains("New bond") && text.contains("eth0"));
}
