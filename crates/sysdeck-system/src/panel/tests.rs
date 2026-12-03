use super::*;
use crate::testing::{loaded, press, sent, snapshot};

#[test]
fn the_cursor_moves_through_the_rows_and_stops_at_the_ends() {
    let mut panel = loaded();
    assert_eq!(panel.row(), Row::Hostname);
    for _ in 0..10 {
        press(&mut panel, KeyCode::Char('j'));
    }
    assert_eq!(panel.row(), Row::Keymap);
    press(&mut panel, KeyCode::Home);
    assert_eq!(panel.row(), Row::Hostname);
    press(&mut panel, KeyCode::Char('k'));
    assert_eq!(panel.row(), Row::Hostname);
    press(&mut panel, KeyCode::End);
    assert_eq!(panel.row(), Row::Keymap);
}

#[test]
fn r_asks_to_read_again_and_an_answer_clears_what_is_pending() {
    let mut panel = loaded();
    press(&mut panel, KeyCode::Char('r'));
    assert_eq!(sent(&mut panel), [Command::Refresh]);
    assert_eq!(panel.pending, 1);
    panel.apply(Box::new(Message::Done(Ok(()))));
    assert_eq!(panel.pending, 0);
    assert!(panel.notice.is_none());
}

#[test]
fn a_failed_change_is_told_with_the_reason() {
    let mut panel = loaded();
    panel.pending = 1;
    panel.apply(Box::new(Message::Done(Err("Read-only file system".into()))));
    assert!(
        panel
            .notice
            .as_deref()
            .unwrap()
            .contains("Read-only file system")
    );
}

#[test]
fn the_state_is_loading_failed_or_ready() {
    let mut panel = SystemPanel::new();
    assert!(matches!(panel.status, Load::Idle));
    assert!(!panel.on_open().is_empty());
    assert!(panel.on_open().is_empty(), "the job is started once");
    assert!(matches!(panel.status, Load::Loading));
    panel.apply(Box::new(Message::Snapshot(Err("no bus".into()))));
    assert!(matches!(panel.status, Load::Failed(_)));
    panel.apply(Box::new(Message::Snapshot(Ok(snapshot()))));
    assert!(panel.snapshot().is_some());
}

#[test]
fn a_message_of_another_panel_is_ignored() {
    let mut panel = loaded();
    panel.apply(Box::new(42_u8));
    assert!(panel.snapshot().is_some());
}

#[test]
fn keys_that_arrive_with_the_focus_on_the_sidebar_are_not_ours() {
    let mut panel = loaded();
    assert!(
        panel
            .handle_key(KeyCode::Char('j'), Focus::Sidebar)
            .is_empty()
    );
    assert_eq!(panel.row(), Row::Hostname);
}

#[test]
fn the_help_lists_the_keys() {
    let keys: Vec<_> = loaded()
        .shortcuts()
        .iter()
        .flat_map(|g| g.shortcuts.iter().map(|s| s.keys.to_string()))
        .collect();
    assert!(keys.iter().any(|k| k.contains("Enter")));
    assert!(keys.iter().any(|k| k == "r"));
}
