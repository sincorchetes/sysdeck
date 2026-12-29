//! The key that makes the profile of an interface log in.

use super::{tests::unopened, *};
use crate::model::tests::link;

fn with_profile(state: LinkState) -> EthernetPanel {
    let mut eth0 = link("eth0", state);
    eth0.profile = Some("/p/1".into());
    unopened(vec![eth0])
}

fn press(panel: &mut EthernetPanel, keys: &[KeyCode]) {
    for key in keys {
        assert!(panel.handle_key(*key, Focus::Work).is_empty());
    }
}

fn typed(panel: &mut EthernetPanel, text: &str) {
    for c in text.chars() {
        press(panel, &[KeyCode::Char(c)]);
    }
}

fn sent(panel: &mut EthernetPanel) -> Vec<Command> {
    let mut receiver = panel.waiting.take().expect("the job has not taken them");
    std::iter::from_fn(|| receiver.try_recv().ok()).collect()
}

#[test]
fn shift_l_opens_the_form_and_it_takes_every_key_while_open() {
    let mut panel = with_profile(LinkState::Connected);
    press(&mut panel, &[KeyCode::Char('L')]);
    assert!(panel.login.is_some() && panel.captures_text());
    typed(&mut panel, "jkx");
    assert!(
        panel.login.is_some(),
        "the keys went to the form, not the list"
    );
    press(&mut panel, &[KeyCode::Esc]);
    assert!(panel.login.is_none() && sent(&mut panel).is_empty());
}

#[test]
fn an_interface_with_no_profile_or_in_a_bond_says_so_and_opens_nothing() {
    let mut panel = unopened(vec![link("eth0", LinkState::Connected)]);
    press(&mut panel, &[KeyCode::Char('L')]);
    assert!(panel.login.is_none() && panel.notice.is_some());
    let mut member = link("eth1", LinkState::Connected);
    member.profile = Some("/p/2".into());
    member.master = Some("bond0".into());
    let mut panel = unopened(vec![member]);
    press(&mut panel, &[KeyCode::Char('L')]);
    assert!(panel.login.is_none());
    assert!(panel.notice.as_deref().unwrap().contains("bond0"));
}

#[test]
fn a_filled_form_sends_the_login_for_the_profile_and_reconnects_an_interface_in_use() {
    let mut panel = with_profile(LinkState::Connected);
    press(&mut panel, &[KeyCode::Char('L')]);
    typed(&mut panel, "ana");
    press(&mut panel, &[KeyCode::Tab, KeyCode::Tab]);
    typed(&mut panel, "hunter2");
    // Past the file of an authority, left empty, to the domain.
    press(&mut panel, &[KeyCode::Tab, KeyCode::Tab]);
    typed(&mut panel, "corp.example.org");
    press(&mut panel, &[KeyCode::Enter]);
    assert!(panel.login.is_none());
    let commands = sent(&mut panel);
    let [
        Command::SaveLogin {
            interface,
            profile,
            login,
            reapply,
        },
    ] = &commands[..]
    else {
        panic!("expected one save: {commands:?}");
    };
    assert_eq!((interface.as_str(), profile.as_str()), ("/nm/eth0", "/p/1"));
    assert_eq!(login.identity, "ana");
    assert!(*reapply);
}

#[test]
fn an_incomplete_form_stays_open_and_sends_nothing() {
    let mut panel = with_profile(LinkState::Disconnected);
    press(&mut panel, &[KeyCode::Char('L'), KeyCode::Enter]);
    assert!(panel.login.is_some());
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn the_key_is_in_the_help_of_the_panel() {
    let groups = with_profile(LinkState::Connected).shortcuts();
    assert!(
        groups
            .iter()
            .flat_map(|g| g.shortcuts.iter())
            .any(|s| s.keys == "L")
    );
}
