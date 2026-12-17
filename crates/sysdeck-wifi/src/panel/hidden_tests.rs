//! The key that joins a network which does not announce its name.

use super::{
    tests::{network, snapshot, unopened},
    *,
};
use crate::model::{Secret, Security};

fn panel(enabled: bool) -> WifiPanel {
    unopened(snapshot(
        enabled,
        LinkState::Disconnected,
        vec![network("cafe", 50, false)],
    ))
}

fn press(panel: &mut WifiPanel, keys: &[KeyCode]) {
    for key in keys {
        assert!(panel.handle_key(*key, Focus::Work).is_empty());
    }
}

fn typed(panel: &mut WifiPanel, text: &str) {
    for c in text.chars() {
        press(panel, &[KeyCode::Char(c)]);
    }
}

fn sent(panel: &mut WifiPanel) -> Vec<Command> {
    let mut receiver = panel.waiting.take().expect("the job has not taken them");
    std::iter::from_fn(|| receiver.try_recv().ok()).collect()
}

#[test]
fn a_opens_the_form_and_it_takes_every_key_while_open() {
    let mut panel = panel(true);
    assert!(!panel.captures_text());
    press(&mut panel, &[KeyCode::Char('a')]);
    assert!(panel.hidden.is_some() && panel.captures_text());
    typed(&mut panel, "jk");
    assert_eq!(panel.hidden.as_ref().unwrap().name, "jk");
}

#[test]
fn escape_closes_the_form_and_sends_nothing() {
    let mut panel = panel(true);
    press(&mut panel, &[KeyCode::Char('a'), KeyCode::Esc]);
    assert!(panel.hidden.is_none());
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn a_filled_form_sends_the_join_and_closes() {
    let mut panel = panel(true);
    press(&mut panel, &[KeyCode::Char('a')]);
    typed(&mut panel, "secret-net");
    press(&mut panel, &[KeyCode::Tab, KeyCode::Tab]);
    typed(&mut panel, "hunter2hunter2");
    press(&mut panel, &[KeyCode::Enter]);
    assert!(panel.hidden.is_none());
    let command = Command::JoinHidden {
        interface: "/nm/wlan0".into(),
        name: "secret-net".into(),
        security: Security::Wpa2,
        password: Secret::for_security(Security::Wpa2, "hunter2hunter2"),
        keep: false,
    };
    assert_eq!(sent(&mut panel), [command]);
}

#[test]
fn with_the_radio_off_it_says_so_and_does_not_open() {
    let mut panel = panel(false);
    press(&mut panel, &[KeyCode::Char('a')]);
    assert!(panel.hidden.is_none());
    assert!(panel.notice.is_some());
}

#[test]
fn the_key_is_in_the_help_of_the_panel() {
    let groups = panel(true).shortcuts();
    assert!(
        groups
            .iter()
            .flat_map(|g| g.shortcuts.iter())
            .any(|s| s.keys == "a")
    );
}
