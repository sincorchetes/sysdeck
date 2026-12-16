//! The key that asks to see what a running or failed unit wrote.

use sysdeck_panel::PanelView;

use super::tests::{key, press, snapshot};
use super::*;
use crate::job::tests_support::Fake;

fn panel() -> AppsPanel {
    let mut p = AppsPanel::with(Arc::new(Fake::default()));
    p.apply(Box::new(Message::Snapshot(Ok(snapshot()))));
    p
}

#[test]
fn l_hands_the_unit_under_the_cursor_to_the_shell_once() {
    let mut p = panel();
    assert!(p.take_log_unit().is_none(), "nothing asked yet");
    press(&mut p, 'l');
    assert_eq!(
        p.take_log_unit().as_deref(),
        Some("app-sysdeck-firefox-1.service")
    );
    assert_eq!(p.take_log_unit(), None, "read once");
    assert!(p.notice.is_none());
}

#[test]
fn a_failed_unit_has_a_log_too() {
    let mut snapshot = snapshot();
    snapshot.running[0].active_state = "failed".into();
    snapshot.running[0].sub_state = "failed".into();
    let mut p = AppsPanel::with(Arc::new(Fake::default()));
    p.apply(Box::new(Message::Snapshot(Ok(snapshot))));
    press(&mut p, 'l');
    assert!(p.take_log_unit().is_some());
}

#[test]
fn on_a_row_that_is_not_a_unit_it_says_so_and_asks_for_nothing() {
    let mut p = panel();
    key(&mut p, KeyCode::Down);
    assert!(p.launchable().is_some(), "the cursor is on a favorite");
    press(&mut p, 'l');
    assert_eq!(p.take_log_unit(), None);
    assert!(p.notice.as_ref().is_some_and(|(_, good)| !good));
}

#[test]
fn the_key_is_listed_in_the_help() {
    let help = panel().shortcuts();
    assert!(
        help.iter()
            .flat_map(|group| &group.shortcuts)
            .any(|shortcut| shortcut.keys == "l"),
    );
}
