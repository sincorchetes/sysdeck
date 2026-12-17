use std::collections::{BTreeMap, HashMap};

use super::*;
use crate::{job::Done, secret::Secret};

pub(crate) fn item(id: &str, name: &str, kind: &str) -> Item {
    Item {
        id: id.repeat(32).chars().take(32).collect(),
        kind: kind.into(),
        name: name.into(),
        attributes: BTreeMap::from([("user".to_owned(), "ana".to_owned())]),
    }
}

pub(crate) fn snapshot(vault: Vault, items: Vec<Item>) -> Snapshot {
    Snapshot {
        vault,
        items,
        codes: HashMap::new(),
        login_slot: false,
    }
}

/// A panel that has read the keyring in this state.
pub(crate) fn with(vault: Vault, items: Vec<Item>) -> KeyringPanel {
    let mut panel = KeyringPanel::new();
    panel.status = Load::Ready(snapshot(vault, items));
    panel
}

pub(crate) fn open_with_two() -> KeyringPanel {
    with(
        Vault::Unlocked,
        vec![item("a", "bank", "password"), item("b", "mail", "totp")],
    )
}

pub(crate) fn press(panel: &mut KeyringPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

pub(crate) fn type_in(panel: &mut KeyringPanel, text: &str) {
    for c in text.chars() {
        press(panel, KeyCode::Char(c));
    }
}

/// What was queued for the job, not counting the nudges that say someone is there.
pub(crate) fn sent(panel: &mut KeyringPanel) -> Vec<Command> {
    let rx = panel.waiting.as_mut().expect("the job was not started");
    let mut all = Vec::new();
    while let Ok(command) = rx.try_recv() {
        if command != Command::Touch {
            all.push(command);
        }
    }
    all
}

#[test]
fn the_panel_is_named_and_starts_the_job_once() {
    let mut panel = KeyringPanel::new();
    assert_eq!((panel.id(), panel.icon()), (ID, "\u{f2c1}"));
    assert_eq!(panel.on_open().len(), 1);
    assert!(panel.on_open().is_empty());
    assert_eq!(panel.status, Load::Loading);
}

#[test]
fn another_focus_gets_no_keys() {
    let mut panel = open_with_two();
    assert!(
        panel
            .handle_key(KeyCode::Char('j'), Focus::Sidebar)
            .is_empty()
    );
    assert_eq!(panel.current().unwrap().name, "bank");
}

#[test]
fn with_no_vault_enter_asks_for_a_password_and_sends_a_new_vault() {
    let mut panel = with(Vault::Missing, vec![]);
    press(&mut panel, KeyCode::Enter);
    assert!(panel.captures_text());
    type_in(&mut panel, "correct horse");
    press(&mut panel, KeyCode::Tab);
    type_in(&mut panel, "correct horse");
    press(&mut panel, KeyCode::Enter);
    assert!(!panel.captures_text());
    assert_eq!(
        sent(&mut panel),
        [Command::Create {
            password: Secret::new("correct horse"),
            login: true
        }]
    );
    assert_eq!(panel.pending, 1);
}

#[test]
fn a_box_that_is_cancelled_sends_nothing() {
    let mut panel = with(Vault::Locked, vec![]);
    press(&mut panel, KeyCode::Char('u'));
    assert!(panel.captures_text());
    press(&mut panel, KeyCode::Esc);
    assert!(!panel.captures_text());
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn a_locked_keyring_is_unlocked_with_a_password_and_does_nothing_else() {
    let mut panel = with(Vault::Locked, vec![]);
    for code in ['a', 'e', 'x', 'L', 'P', 'j', 'c'] {
        press(&mut panel, KeyCode::Char(code));
        assert!(!panel.captures_text(), "{code}");
    }
    press(&mut panel, KeyCode::Enter);
    type_in(&mut panel, "correct horse");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Command::Unlock(Secret::new("correct horse"))]
    );
}

#[test]
fn a_keyring_that_is_missing_does_not_take_the_keys_of_an_open_one() {
    let mut panel = with(Vault::Missing, vec![]);
    for code in ['a', 'e', 'x', 'L', 'P'] {
        press(&mut panel, KeyCode::Char(code));
    }
    assert!(!panel.captures_text() && sent(&mut panel).is_empty());
}

#[test]
fn the_cursor_moves_and_stops_at_the_ends_and_stays_on_its_entry() {
    let mut panel = open_with_two();
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Down);
    assert_eq!(panel.current().unwrap().name, "mail");
    press(&mut panel, KeyCode::Char('k'));
    press(&mut panel, KeyCode::Up);
    assert_eq!(panel.current().unwrap().name, "bank");
    press(&mut panel, KeyCode::Char('j'));
    panel.status = Load::Ready(snapshot(
        Vault::Unlocked,
        vec![
            item("z", "zero", "password"),
            item("a", "bank", "password"),
            item("b", "mail", "totp"),
        ],
    ));
    assert_eq!(panel.current().unwrap().name, "mail");
    panel.status = Load::Ready(snapshot(
        Vault::Unlocked,
        vec![item("a", "bank", "password")],
    ));
    assert_eq!(panel.current().unwrap().name, "bank");
}

#[test]
fn nothing_to_select_in_an_empty_keyring_and_no_key_breaks() {
    let mut panel = with(Vault::Unlocked, vec![]);
    for code in ['j', 'k', 'c', 'e', 'x'] {
        press(&mut panel, KeyCode::Char(code));
    }
    assert!(panel.current().is_none() && !panel.captures_text() && sent(&mut panel).is_empty());
}

#[test]
fn copying_asks_for_the_secret_or_for_the_code_of_a_one_time_entry() {
    let mut panel = open_with_two();
    press(&mut panel, KeyCode::Enter);
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Char('c'));
    let copies = sent(&mut panel);
    assert!(matches!(&copies[0], Command::Copy { name, code: false, .. } if name == "bank"));
    assert!(matches!(&copies[1], Command::Copy { name, code: true, .. } if name == "mail"));
}

#[test]
fn adding_and_changing_and_the_password_open_their_boxes() {
    let mut panel = open_with_two();
    for code in ['a', 'e', 'P'] {
        press(&mut panel, KeyCode::Char(code));
        assert!(panel.captures_text(), "{code}");
        press(&mut panel, KeyCode::Esc);
        assert!(!panel.captures_text(), "{code}");
    }
}

#[test]
fn deleting_asks_first_and_only_a_yes_deletes() {
    let mut panel = open_with_two();
    press(&mut panel, KeyCode::Char('x'));
    assert!(panel.captures_text());
    assert_eq!(panel.deleting.as_ref().unwrap().name, "bank");
    press(&mut panel, KeyCode::Char('n'));
    assert!(!panel.captures_text() && sent(&mut panel).is_empty());
    press(&mut panel, KeyCode::Char('x'));
    press(&mut panel, KeyCode::Char('y'));
    let sent = sent(&mut panel);
    assert!(matches!(&sent[..], [Command::Delete { name, .. }] if name == "bank"));
}

#[test]
fn locking_and_asking_again_are_sent() {
    let mut panel = open_with_two();
    press(&mut panel, KeyCode::Char('L'));
    press(&mut panel, KeyCode::Char('r'));
    assert_eq!(sent(&mut panel), [Command::Lock, Command::Refresh]);
}

#[test]
fn what_was_copied_goes_to_the_clipboard_once() {
    let mut panel = open_with_two();
    panel.arrived(Message::Done(Ok(Done::Copied {
        name: "bank".into(),
        text: Secret::new("s3cret"),
    })));
    assert_eq!(panel.take_clipboard().as_deref(), Some("s3cret"));
    assert_eq!(panel.take_clipboard(), None);
    assert!(panel.info.as_deref().unwrap().contains("bank"));
}
