//! The panel on screen: its heading, its columns, the row that is marked, the foot, and the cursor going
//! down a long list.

use std::sync::Arc;

use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};
use sysdeck_panel::PanelView;

use super::tests::*;
use super::*;
use crate::fake::Fake;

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
