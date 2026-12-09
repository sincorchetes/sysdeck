use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::job::tests::{Fake, record};

fn panel() -> AuditEventsPanel {
    AuditEventsPanel::with(Arc::new(Fake(Ok(vec![]))))
}

fn three() -> AuditEventsPanel {
    let mut panel = panel();
    panel.apply(Box::new(Reading(Ok(vec![
        record("USER_AUTH", Outcome::Failed, "mallory", 3_000_000),
        record("USER_LOGIN", Outcome::Success, "alice", 2_000_000),
        record("SERVICE_START", Outcome::Unsaid, "root", 1_000_000),
    ]))));
    panel
}

fn press(panel: &mut AuditEventsPanel, c: char) {
    panel.handle_key(KeyCode::Char(c), Focus::Work);
}

fn screen(panel: &mut AuditEventsPanel) -> String {
    let mut terminal = Terminal::new(TestBackend::new(120, 20)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..20)
        .map(|y| {
            (0..120)
                .map(|x| buffer[(x, y)].symbol().to_owned())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn nothing_is_read_until_the_panel_is_opened_and_then_only_once() {
    let mut panel = panel();
    assert!(panel.result.is_none() && panel.waiting.is_some());
    assert_eq!(panel.on_open().len(), 1);
    assert!(panel.on_open().is_empty());
}

#[tokio::test]
async fn opening_reads_the_journal_through_the_job() {
    let mut panel = AuditEventsPanel::with(Arc::new(Fake(Ok(vec![record(
        "USER_LOGIN",
        Outcome::Success,
        "a",
        5,
    )]))));
    let job = panel.on_open().pop().expect("a job");
    let (tx, mut updates) = mpsc::channel(4);
    tokio::spawn(job.into_future(tx));
    let update = updates.recv().await.expect("the job answers");
    assert_eq!(update.panel, crate::ID);
    panel.apply(update.message);
    assert_eq!(panel.visible().len(), 1);
}

#[test]
fn r_reads_again_and_other_keys_ask_nothing() {
    let mut panel = panel();
    let (asks, mut waiting) = mpsc::channel(QUEUED);
    panel.asks = asks;
    press(&mut panel, 'x');
    assert!(waiting.try_recv().is_err());
    press(&mut panel, 'r');
    assert!(waiting.try_recv().is_ok());
    assert!(panel.result.is_none());
}

#[test]
fn f_shows_only_what_failed_and_again_shows_everything() {
    let mut panel = three();
    press(&mut panel, 'j');
    press(&mut panel, 'f');
    assert_eq!(panel.visible().len(), 1);
    assert_eq!(panel.cursor, 0, "the cursor goes back to the top");
    assert_eq!(panel.selected().unwrap().user, "mallory");
    assert!(screen(&mut panel).contains("What failed"));
    press(&mut panel, 'f');
    assert_eq!(panel.visible().len(), 3);
}

#[test]
fn the_cursor_stays_inside_the_list_and_keys_wait_for_the_focus() {
    let mut panel = three();
    for _ in 0..9 {
        press(&mut panel, 'j');
    }
    assert_eq!(panel.selected().unwrap().user, "root");
    panel.handle_key(KeyCode::Char('k'), Focus::Sidebar);
    assert_eq!(panel.cursor, 2);
}

#[test]
fn it_lists_the_records_with_their_result() {
    let mut panel = three();
    let screen = screen(&mut panel);
    for wanted in [
        "FAILED",
        "ok",
        "USER_AUTH",
        "mallory",
        "SERVICE_START",
        "The record as written",
    ] {
        assert!(screen.contains(wanted), "{wanted}\n{screen}");
    }
}

#[test]
fn what_cannot_be_shown_is_said() {
    for (result, wanted) in [
        (Err(Trouble::Unreadable), "cannot be read by your user"),
        (
            Err(Trouble::Other("boom".into())),
            "Cannot read the journal: boom",
        ),
        (Ok(vec![]), "audit=1"),
        (
            Ok(vec![record("USER_LOGIN", Outcome::Success, "a", 1)]),
            "ok",
        ),
    ] {
        let mut panel = panel();
        assert!(screen(&mut panel).contains("Reading the journal"));
        panel.apply(Box::new(Reading(result)));
        let screen = screen(&mut panel);
        assert!(screen.contains(wanted), "{wanted}\n{screen}");
    }
    let mut panel = AuditEventsPanel::with(Arc::new(Fake(Ok(vec![]))));
    panel.apply(Box::new(Reading(Ok(vec![record(
        "USER_LOGIN",
        Outcome::Success,
        "a",
        1,
    )]))));
    press(&mut panel, 'f');
    assert!(screen(&mut panel).contains("Nothing failed"));
}
