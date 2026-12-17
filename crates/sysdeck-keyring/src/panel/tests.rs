use std::collections::{BTreeMap, HashMap};

use super::*;
use crate::{
    job::{Done, Failure},
    secret::Secret,
};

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
        [Command::Create(Secret::new("correct horse"))]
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

#[test]
fn a_failure_is_said_and_what_was_done_is_said_and_the_pending_count_goes_down() {
    let mut panel = open_with_two();
    panel.pending = 2;
    panel.arrived(Message::Done(Err(Failure::Password)));
    assert!(panel.notice.as_deref().unwrap().contains("password"));
    panel.arrived(Message::Done(Ok(Done::Locked)));
    assert!(panel.info.as_deref().unwrap().contains("locked"));
    assert_eq!(panel.pending, 0);
    panel.arrived(Message::Done(Ok(Done::Refreshed)));
    assert_eq!(panel.pending, 0, "never below nothing");
}

#[test]
fn the_nudge_that_says_someone_is_there_is_not_news() {
    let mut panel = open_with_two();
    panel.arrived(Message::Done(Ok(Done::Refreshed)));
    assert_eq!(panel.info, None);
}

#[test]
fn a_state_that_cannot_be_read_is_a_failure_and_a_state_is_kept() {
    let mut panel = KeyringPanel::new();
    panel.arrived(Message::State(Err(Failure::NoService)));
    assert!(matches!(&panel.status, Load::Failed(why) if why.contains("not running")));
    panel.arrived(Message::State(Ok(snapshot(Vault::Locked, vec![]))));
    assert_eq!(panel.vault(), Vault::Locked);
}

#[test]
fn a_key_clears_the_last_message() {
    let mut panel = open_with_two();
    panel.notice = Some("old".into());
    panel.info = Some("old".into());
    press(&mut panel, KeyCode::Char('j'));
    assert!(panel.notice.is_none() && panel.info.is_none());
}

#[test]
fn the_service_is_told_someone_is_there_once_in_a_while_and_only_when_open() {
    let start = Instant::now();
    let mut panel = open_with_two();
    panel.touch(start);
    panel.touch(start + Duration::from_secs(5));
    panel.touch(start + TOUCH_EVERY);
    let rx = panel.waiting.as_mut().unwrap();
    assert_eq!(rx.try_recv(), Ok(Command::Touch));
    assert_eq!(rx.try_recv(), Ok(Command::Touch));
    assert!(rx.try_recv().is_err());
    let mut locked = with(Vault::Locked, vec![]);
    locked.touch(start);
    assert!(locked.waiting.as_mut().unwrap().try_recv().is_err());
}

#[test]
fn a_full_queue_says_it_is_busy_and_keeps_the_box() {
    let mut panel = with(Vault::Locked, vec![]);
    for _ in 0..QUEUED_COMMANDS {
        assert!(panel.send(Command::Refresh));
    }
    press(&mut panel, KeyCode::Char('u'));
    type_in(&mut panel, "pw");
    press(&mut panel, KeyCode::Enter);
    assert!(
        panel.captures_text(),
        "the box stays so nothing typed is lost"
    );
    assert!(panel.notice.as_deref().unwrap().contains("Too many"));
}

#[test]
fn the_panel_says_its_title_its_help_and_its_keys_in_words() {
    let panel = KeyringPanel::new();
    assert_eq!(panel.title(), "Keyring");
    assert!(panel.help().contains("Enter: copy"));
    let groups = panel.shortcuts();
    assert_eq!(groups.len(), 1);
}

#[test]
fn a_message_from_the_job_reaches_the_panel_and_is_drawn() {
    use ratatui::{Terminal, backend::TestBackend};
    let mut panel = KeyringPanel::new();
    panel.apply(Box::new(Message::State(Ok(snapshot(
        Vault::Unlocked,
        vec![item("a", "bank", "password")],
    )))));
    assert_eq!(panel.items().len(), 1);
    // Something else sent to the panel is ignored.
    panel.apply(Box::new(7_u8));
    assert_eq!(panel.items().len(), 1);
    let mut terminal = Terminal::new(TestBackend::new(80, 6)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let text: String = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect();
    assert!(text.contains("bank"));
}

#[test]
fn a_nudge_counts_as_a_command_sent() {
    let mut panel = open_with_two();
    panel.touch(Instant::now());
    assert_eq!(panel.pending, 1);
}
