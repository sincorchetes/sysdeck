use std::sync::Arc;

use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};
use sysdeck_panel::{Focus, Job, PanelView};
use tokio::sync::mpsc;

use super::*;
use crate::fake::Fake;

pub(super) const READ: u64 = 1_700_100_000;

pub(super) fn calendar(
    name: &str,
    state: &str,
    late: &str,
    ok: &str,
    failed: &str,
    next: &str,
) -> String {
    format!(
        "calendar {name} state={state} late={late} ok={ok} failed={failed} last={ok} next={next}"
    )
}

pub(super) fn fake(lines: &[String]) -> Arc<Fake> {
    let fake = Arc::new(Fake::new());
    *fake.report.lock().unwrap() = Ok(lines.to_vec());
    fake
}

pub(super) fn screen(panel: &mut StatusPanel) -> String {
    rust_i18n::set_locale("en-US");
    let mut terminal = Terminal::new(TestBackend::new(120, 16)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    terminal.backend().to_string()
}

pub(super) async fn settle(panel: &mut StatusPanel, jobs: Vec<Job>) {
    for job in jobs {
        let (tx, mut rx) = mpsc::channel(4);
        job.into_future(tx).await;
        while let Ok(update) = rx.try_recv() {
            panel.apply(update.message);
        }
    }
}

pub(super) async fn opened(fake: &Arc<Fake>) -> StatusPanel {
    let mut panel = StatusPanel::new(fake.clone());
    let jobs = panel.on_open();
    settle(&mut panel, jobs).await;
    // The tests do not want the moment of the machine: what is on screen is read as of `READ`.
    panel.read_at = Some(READ);
    panel
}

pub(super) async fn key(panel: &mut StatusPanel, code: KeyCode) {
    let jobs = panel.handle_key(code, Focus::Work);
    settle(panel, jobs).await;
    panel.read_at = Some(READ);
}

#[tokio::test]
async fn it_reads_when_it_is_opened_and_shows_a_row_for_each_volume() {
    let fake = fake(&[
        "volume vg0/data".into(),
        "volume vg0/home".into(),
        calendar(
            "vg0/data",
            "current",
            "no",
            &(READ - 7200).to_string(),
            "-",
            "3600",
        ),
        calendar(
            "vg0/home",
            "offline",
            "43200",
            &(READ - 200_000).to_string(),
            "-",
            "now",
        ),
    ]);
    let mut panel = opened(&fake).await;
    let seen = screen(&mut panel);
    assert!(
        seen.contains("vg0/data") && seen.contains("vg0/home"),
        "{seen}"
    );
    assert!(
        seen.contains("current") && seen.contains("offline"),
        "{seen}"
    );
    assert!(
        seen.contains("2 h ago") && seen.contains("2 d ago"),
        "{seen}"
    );
    assert!(
        seen.contains("in 1 h") && seen.contains("due now"),
        "{seen}"
    );
    assert!(seen.contains("12 h"), "late, apart from the state: {seen}");
    assert_eq!(*fake.calls.lock().unwrap(), ["report"]);
}

#[tokio::test]
async fn the_row_under_the_cursor_is_told_in_full() {
    let fake = fake(&[
        "volume vg0/data".into(),
        "volume vg0/home".into(),
        calendar(
            "vg0/data",
            "current",
            "no",
            &(READ - 7200).to_string(),
            "-",
            "3600",
        ),
        calendar(
            "vg0/home",
            "pin-error",
            "5400",
            &(READ - 90_000).to_string(),
            &(READ - 60).to_string(),
            "now",
        ),
    ]);
    let mut panel = opened(&fake).await;
    let first = screen(&mut panel);
    assert!(
        first.contains("vg0/data: the last copy ended well"),
        "{first}"
    );
    assert!(first.contains("Not late."), "{first}");
    key(&mut panel, KeyCode::Down).await;
    let second = screen(&mut panel);
    assert!(second.contains("is where it should be"), "{second}");
    assert!(second.contains("Late for 1 h"), "{second}");
    assert!(second.contains("Last failure: 1 min ago ("), "{second}");
    assert!(
        second.contains("1 d ago ("),
        "the relative and the absolute time: {second}"
    );
}

#[tokio::test]
async fn offline_and_pin_error_are_never_the_same_thing() {
    let fake = fake(&[
        "volume vg/a".into(),
        "volume vg/b".into(),
        calendar("vg/a", "offline", "no", "-", "-", "now"),
        calendar("vg/b", "pin-error", "no", "-", "-", "now"),
    ]);
    let mut panel = opened(&fake).await;
    let seen = screen(&mut panel);
    assert!(
        seen.contains("offline") && seen.contains("wrong repo"),
        "{seen}"
    );
    assert!(screen(&mut panel).contains("disk of the repository is away"));
    key(&mut panel, KeyCode::Char('j')).await;
    assert!(screen(&mut panel).contains("Somebody has to look"));
}

#[tokio::test]
async fn a_time_that_is_in_the_future_is_said_so() {
    let fake = fake(&[
        "volume vg/a".into(),
        calendar(
            "vg/a",
            "current",
            "no",
            &(READ + 3600).to_string(),
            "-",
            "now",
        ),
    ]);
    let mut panel = opened(&fake).await;
    assert!(screen(&mut panel).contains("in the future"));
}

#[tokio::test]
async fn a_volume_never_copied_says_never() {
    let fake = fake(&[
        "volume vg/a".into(),
        calendar("vg/a", "new", "no", "-", "-", "now"),
    ]);
    let mut panel = opened(&fake).await;
    let seen = screen(&mut panel);
    assert!(seen.contains("has never been copied"), "{seen}");
    assert!(seen.contains("Last good copy: never."), "{seen}");
}

#[tokio::test]
async fn what_the_service_could_not_say_is_said_and_the_other_rows_stay() {
    let fake = fake(&[
        "volume vg/a".into(),
        "volume vg/b".into(),
        "calendar vg/a state=unreadable".into(),
        "garbage".into(),
        "run 00000000000000a1 left".into(),
        "run 00000000000000a2 alive".into(),
    ]);
    let mut panel = opened(&fake).await;
    let seen = screen(&mut panel);
    assert!(
        seen.contains("unreadable") && seen.contains("not said"),
        "{seen}"
    );
    assert!(
        seen.contains("1 lines of the status were not understood"),
        "{seen}"
    );
    assert!(seen.contains("Runs: 1 going, 1 left by a crash"), "{seen}");
}

#[tokio::test]
async fn a_profile_that_cannot_be_used_and_too_many_lines_are_both_said() {
    let mut lines = vec!["calendar unavailable profile".to_owned()];
    lines.extend((0..300).map(|n| format!("volume vg/v{n}")));
    let mut panel = opened(&fake(&lines)).await;
    let seen = screen(&mut panel);
    assert!(
        seen.contains("profile of the calendar cannot be used"),
        "{seen}"
    );
    assert!(seen.contains("More than 256 lines came"), "{seen}");
}

#[tokio::test]
async fn an_empty_list_a_failure_and_a_reading_each_say_so() {
    let mut panel = opened(&fake(&[])).await;
    assert!(screen(&mut panel).contains("No volume is on the list"));
    let failing = fake(&[]);
    *failing.report.lock().unwrap() = Err(Failure::Denied);
    let mut panel = opened(&failing).await;
    assert!(screen(&mut panel).contains("The status could not be read. Not authorized"));
    let mut panel = StatusPanel::new(failing);
    assert!(screen(&mut panel).is_empty() || !screen(&mut panel).contains("Not authorized"));
    let jobs = panel.on_open();
    assert_eq!(jobs.len(), 1);
    assert!(screen(&mut panel).contains("Reading how the copies stand"));
}

#[tokio::test]
async fn it_is_read_again_only_when_asked_and_the_cursor_stays_inside() {
    let fake = fake(&[
        "volume vg/a".into(),
        "volume vg/b".into(),
        "volume vg/c".into(),
    ]);
    let mut panel = opened(&fake).await;
    key(&mut panel, KeyCode::End).await;
    assert_eq!(panel.cursor, 2);
    *fake.report.lock().unwrap() = Ok(vec!["volume vg/a".into()]);
    key(&mut panel, KeyCode::F(5)).await;
    assert_eq!(panel.cursor, 0, "the list is shorter now");
    assert_eq!(fake.calls.lock().unwrap().len(), 2);
    key(&mut panel, KeyCode::Down).await;
    key(&mut panel, KeyCode::PageDown).await;
    key(&mut panel, KeyCode::Up).await;
    key(&mut panel, KeyCode::PageUp).await;
    key(&mut panel, KeyCode::Home).await;
    assert_eq!(
        fake.calls.lock().unwrap().len(),
        2,
        "keys of the cursor ask nothing"
    );
}

#[tokio::test]
async fn the_sidebar_keys_and_other_messages_are_not_the_panels() {
    let fake = fake(&["volume vg/a".into()]);
    let mut panel = opened(&fake).await;
    assert!(panel.handle_key(KeyCode::F(5), Focus::Sidebar).is_empty());
    panel.apply(Box::new(3_u8));
    assert!(screen(&mut panel).contains("vg/a"));
    assert_eq!(panel.id(), ID);
    assert_eq!(panel.title(), "Status");
    assert!(panel.help().contains("F5"));
    assert_eq!(panel.shortcuts().len(), 1);
}
