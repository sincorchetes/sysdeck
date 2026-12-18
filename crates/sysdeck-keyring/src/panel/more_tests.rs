//! What arrives from the job, what the panel says about it, and how often it nudges the service.

use super::{
    tests::{item, open_with_two, press, sent, snapshot, type_in, with},
    *,
};
use crate::job::{Command, Done, Failure};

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
fn a_file_that_changed_is_said_with_the_two_ways_out() {
    let mut panel = open_with_two();
    panel.arrived(Message::Done(Err(Failure::Changed)));
    let said = panel.notice.unwrap();
    assert!(said.contains("nothing was saved"), "{said}");
    assert!(said.contains("E ") && said.contains("R "), "{said}");
}

#[test]
fn r_capital_reads_the_file_again_and_asks_for_the_password() {
    let mut panel = open_with_two();
    press(&mut panel, KeyCode::Char('R'));
    assert_eq!(sent(&mut panel), [Command::Lock]);
    assert!(matches!(&panel.form, Some(Form::Unlock(_))));
}

#[test]
fn r_capital_with_something_kept_apart_asks_first_and_only_a_second_one_goes_on() {
    let mut panel = open_with_two();
    panel.arrived(Message::Done(Err(Failure::Changed)));
    assert!(panel.kept_apart);
    press(&mut panel, KeyCode::Char('R'));
    // Nothing was sent and nothing was dropped: it was asked, and the way to keep it was said.
    assert!(sent(&mut panel).is_empty());
    assert!(panel.form.is_none());
    let asked = panel.notice.clone().unwrap();
    assert!(asked.contains("E ") && asked.contains("R "), "{asked}");
    press(&mut panel, KeyCode::Char('R'));
    assert_eq!(sent(&mut panel), [Command::Lock]);
    assert!(matches!(&panel.form, Some(Form::Unlock(_))));
}

#[test]
fn any_other_key_between_the_two_r_takes_the_question_back() {
    let mut panel = open_with_two();
    panel.arrived(Message::Done(Err(Failure::Changed)));
    press(&mut panel, KeyCode::Char('R'));
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Char('R'));
    // The second one is the first of a new question, not a yes.
    assert!(sent(&mut panel).is_empty());
    assert!(panel.form.is_none());
}

#[test]
fn locking_forgets_what_was_kept_apart_and_r_goes_on_at_once_again() {
    let mut panel = open_with_two();
    panel.arrived(Message::Done(Err(Failure::Changed)));
    panel.arrived(Message::Done(Ok(Done::Locked)));
    assert!(!panel.kept_apart);
    let mut unlocked = open_with_two();
    press(&mut unlocked, KeyCode::Char('R'));
    assert_eq!(sent(&mut unlocked), [Command::Lock]);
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
