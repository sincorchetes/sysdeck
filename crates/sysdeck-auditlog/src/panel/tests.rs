use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::job::tests::{Fake, record};

const DONE: &str = "uid 1000 asked \"set\" for pid 0 (x): done";
const REFUSED: &str = "uid 1001 asked \"stop\" for pid 7 (y): refused: not allowed";

fn panel(result: Result<Vec<Record>, Trouble>) -> AuditLogPanel {
    AuditLogPanel::with(Arc::new(Fake(result)))
}

fn two() -> AuditLogPanel {
    let mut panel = panel(Ok(vec![]));
    panel.apply(Box::new(Reading(Ok(vec![
        record("sysdeck-fand", REFUSED, 2_000_000),
        record("sysdeck-gpud", DONE, 1_000_000),
    ]))));
    panel
}

fn press(panel: &mut AuditLogPanel, c: char) {
    panel.handle_key(KeyCode::Char(c), Focus::Work);
}

fn screen(panel: &mut AuditLogPanel) -> String {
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
    let mut panel = panel(Ok(vec![]));
    assert!(panel.result.is_none() && panel.waiting.is_some());
    assert_eq!(panel.on_open().len(), 1);
    assert!(panel.on_open().is_empty());
}

#[tokio::test]
async fn opening_reads_the_journal_through_the_job() {
    let mut panel = panel(Ok(vec![record("sysdeck-fand", DONE, 5)]));
    let job = panel.on_open().pop().expect("a job");
    let (tx, mut updates) = mpsc::channel(4);
    tokio::spawn(job.into_future(tx));
    let update = updates.recv().await.expect("the job answers");
    assert_eq!(update.panel, crate::ID);
    panel.apply(update.message);
    assert_eq!(panel.records().len(), 1);
}

#[test]
fn r_reads_again_and_other_keys_ask_nothing() {
    let mut panel = panel(Ok(vec![]));
    let (asks, mut waiting) = mpsc::channel(QUEUED);
    panel.asks = asks;
    press(&mut panel, 'x');
    assert!(waiting.try_recv().is_err());
    press(&mut panel, 'r');
    assert!(waiting.try_recv().is_ok());
    assert!(panel.result.is_none());
}

#[test]
fn the_cursor_stays_inside_the_list_and_keys_wait_for_the_focus() {
    let mut panel = two();
    for _ in 0..5 {
        press(&mut panel, 'j');
    }
    assert_eq!(panel.selected().unwrap().unit, "sysdeck-gpud");
    panel.handle_key(KeyCode::Char('k'), Focus::Sidebar);
    assert_eq!(panel.cursor, 1);
    press(&mut panel, 'k');
    assert_eq!(panel.selected().unwrap().unit, "sysdeck-fand");
}

#[test]
fn it_lists_the_requests_and_marks_the_refused_ones() {
    let mut panel = two();
    let screen = screen(&mut panel);
    for wanted in [
        "1970-01-01",
        "REFUSED",
        "done",
        "sysdeck-fand",
        "sysdeck-gpud",
        "Written by sysdeck-fand",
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
        (Ok(vec![]), "No requests written down yet"),
    ] {
        let mut panel = panel(Ok(vec![]));
        assert!(screen(&mut panel).contains("Reading the journal"));
        panel.apply(Box::new(Reading(result)));
        assert!(screen(&mut panel).contains(wanted));
    }
}
