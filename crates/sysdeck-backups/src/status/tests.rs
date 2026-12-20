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

#[test]
fn the_spans_use_the_biggest_unit_that_fits() {
    for (seconds, said) in [
        (0, "0 s"),
        (59, "59 s"),
        (60, "1 min"),
        (3599, "59 min"),
        (3600, "1 h"),
        (86_399, "23 h"),
        (86_400, "1 d"),
        (259_200, "3 d"),
    ] {
        rust_i18n::set_locale("en-US");
        assert_eq!(draw::span(seconds), said, "{seconds}");
    }
}

#[tokio::test]
async fn the_cursor_goes_by_one_by_a_page_and_to_the_ends() {
    let volumes: Vec<String> = (0..25).map(|n| format!("volume vg/v{n:02}")).collect();
    let mut panel = opened(&fake(&volumes)).await;
    for (code, row) in [
        (KeyCode::Down, 1),
        (KeyCode::Char('j'), 2),
        (KeyCode::Up, 1),
        (KeyCode::Char('k'), 0),
        (KeyCode::PageDown, 10),
        (KeyCode::PageDown, 20),
        (KeyCode::PageDown, 24),
        (KeyCode::PageUp, 14),
        (KeyCode::End, 24),
        (KeyCode::Home, 0),
        (KeyCode::PageUp, 0),
    ] {
        key(&mut panel, code).await;
        assert_eq!(panel.cursor, row, "{code:?}");
    }
}

#[tokio::test]
async fn what_is_read_says_when_it_was_by_the_clock_of_the_machine() {
    let before = now();
    let mut panel = StatusPanel::new(fake(&["volume vg/a".into()]));
    let jobs = panel.on_open();
    settle(&mut panel, jobs).await;
    let after = now();
    let at = panel.read_at.unwrap();
    assert!(before <= at && at <= after, "{before} {at} {after}");
    assert!(at > 1_700_000_000, "it is the wall clock and not a count");
}

#[test]
fn the_tab_has_its_icon() {
    assert_eq!(StatusPanel::new(Arc::new(Fake::new())).icon(), "\u{f187}");
}

#[tokio::test]
async fn the_screen_has_its_heading_when_it_was_read_and_its_columns() {
    let mut panel = opened(&fake(&["volume vg/a".into()])).await;
    let seen = screen(&mut panel);
    assert!(
        seen.contains("How the copies stand") && seen.contains("read at"),
        "{seen}"
    );
    for column in ["VOLUME", "STATE", "LATE", "LAST GOOD", "NEXT"] {
        assert!(seen.contains(column), "{column}: {seen}");
    }
}

#[tokio::test]
async fn the_row_under_the_cursor_is_the_marked_one() {
    let volumes: Vec<String> = (0..3).map(|n| format!("volume vg/v{n}")).collect();
    let mut panel = opened(&fake(&volumes)).await;
    key(&mut panel, KeyCode::Down).await;
    rust_i18n::set_locale("en-US");
    let mut terminal = Terminal::new(TestBackend::new(120, 16)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer().clone();
    // The way is the first line, the columns the second, and the rows begin under them.
    let marked = |row: u16| buffer[(30, row)].bg == sysdeck_panel::palette::surface();
    assert!(!marked(2) && marked(3) && !marked(4));
}

#[tokio::test]
async fn the_last_row_can_be_reached_with_many_volumes() {
    let volumes: Vec<String> = (0..40).map(|n| format!("volume vg/v{n:02}")).collect();
    let mut panel = opened(&fake(&volumes)).await;
    key(&mut panel, KeyCode::End).await;
    let seen = screen(&mut panel);
    assert!(seen.contains("vg/v39"), "{seen}");
    assert!(!seen.contains("vg/v00"));
}

#[tokio::test]
async fn a_time_that_is_the_moment_of_the_reading_is_not_in_the_future() {
    let fake = fake(&[
        "volume vg/a".into(),
        calendar("vg/a", "current", "no", &READ.to_string(), "-", "now"),
    ]);
    let mut panel = opened(&fake).await;
    let seen = screen(&mut panel);
    assert!(
        seen.contains("0 s ago") && !seen.contains("in the future"),
        "{seen}"
    );
}

#[tokio::test]
async fn nothing_is_warned_of_when_there_is_nothing_to_warn_of() {
    let mut panel = opened(&fake(&["volume vg/a".into()])).await;
    let seen = screen(&mut panel);
    assert!(
        !seen.contains("not understood") && !seen.contains("Runs:"),
        "{seen}"
    );
}

#[tokio::test]
async fn the_runs_are_said_whatever_kind_is_the_only_one() {
    for (line, said) in [
        (
            "run 00000000000000a1 alive",
            "Runs: 1 going, 0 left by a crash, 0 not known",
        ),
        (
            "run 00000000000000a1 left",
            "Runs: 0 going, 1 left by a crash, 0 not known",
        ),
        (
            "run 00000000000000a1 unknown",
            "Runs: 0 going, 0 left by a crash, 1 not known",
        ),
    ] {
        let mut panel = opened(&fake(&["volume vg/a".into(), line.into()])).await;
        assert!(screen(&mut panel).contains(said), "{line}");
    }
}

#[tokio::test]
async fn the_row_under_the_cursor_is_always_on_screen_as_it_goes_down() {
    let volumes: Vec<String> = (0..30).map(|n| format!("volume vg/v{n:02}")).collect();
    let mut panel = opened(&fake(&volumes)).await;
    for row in 0..30 {
        let seen = screen(&mut panel);
        let in_the_table = seen
            .lines()
            .any(|l| l.contains(&format!("vg/v{row:02}")) && l.contains("not said"));
        assert!(in_the_table, "row {row}: {seen}");
        key(&mut panel, KeyCode::Down).await;
    }
}

#[tokio::test]
async fn a_dataset_is_a_row_with_its_prefix_and_its_story() {
    let fake = fake(&[
        "volume zfs:tank/home".into(),
        calendar(
            "zfs:tank/home",
            "offline",
            "7200",
            &(READ - 90_000).to_string(),
            "-",
            "now",
        ),
    ]);
    let mut panel = opened(&fake).await;
    let seen = screen(&mut panel);
    assert!(
        seen.contains("zfs:tank/home") && seen.contains("offline"),
        "{seen}"
    );
    assert!(
        seen.contains("zfs:tank/home: the disk of the repository is away"),
        "{seen}"
    );
}
