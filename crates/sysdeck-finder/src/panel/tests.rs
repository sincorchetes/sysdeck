#![allow(clippy::unwrap_used)]

use std::time::Duration;

use crossterm::event::{KeyCode, KeyEventKind, KeyEventState, KeyModifiers};
use sysdeck_panel::Update;
use tokio::sync::mpsc;

use super::*;
use crate::model::IndexState;
use crate::testing::{FakeScanner, Place};

const NOW: u64 = 1_300;

fn clock() -> u64 {
    NOW
}

fn panel_in(place: &Place, scanner: Arc<dyn Scanner>) -> FinderPanel {
    FinderPanel::with(Some(place.plan.clone()), scanner, clock)
}

fn press(panel: &mut FinderPanel, code: KeyCode, modifiers: KeyModifiers, focus: Focus) {
    let key = KeyEvent {
        code,
        modifiers,
        kind: KeyEventKind::Press,
        state: KeyEventState::NONE,
    };
    assert!(panel.handle_key_event(key, focus).is_empty());
}

fn type_in(panel: &mut FinderPanel, text: &str) {
    for c in text.chars() {
        press(panel, KeyCode::Char(c), KeyModifiers::NONE, Focus::Work);
    }
}

fn ctrl(panel: &mut FinderPanel, letter: char) {
    press(
        panel,
        KeyCode::Char(letter),
        KeyModifiers::CONTROL,
        Focus::Work,
    );
}

#[test]
fn the_panel_is_named_and_takes_the_keyboard() {
    let panel = FinderPanel::with(None, FakeScanner::ok(), clock);
    assert_eq!(panel.id(), "finder");
    assert_eq!(panel.icon(), "\u{f002}");
    assert_eq!(panel.title(), "Finder");
    assert!(panel.captures_text());
    assert!(!panel.takes_paste());
    assert!(!panel.wants_mouse());
    assert!(panel.help().contains("Ctrl-Y"));
}

#[test]
fn it_lists_its_keys_for_the_help() {
    let groups = FinderPanel::with(None, FakeScanner::ok(), clock).shortcuts();
    assert_eq!(groups.len(), 1);
    let keys: Vec<_> = groups[0]
        .shortcuts
        .iter()
        .map(|s| s.keys.as_str())
        .collect();
    assert_eq!(
        keys,
        [
            "Up/Down",
            "PgUp/PgDn",
            "Enter",
            "Ctrl-Y",
            "Ctrl-R",
            "Ctrl-U",
            "Esc"
        ]
    );
    assert!(groups[0].shortcuts.iter().all(|s| !s.what.is_empty()));
}

#[test]
fn the_job_starts_the_first_time_the_panel_is_shown_and_not_again() {
    let mut panel = FinderPanel::with(None, FakeScanner::ok(), clock);
    assert_eq!(panel.on_open().len(), 1);
    assert!(panel.on_open().is_empty());
}

#[test]
fn keys_are_the_panels_only_when_the_work_area_has_the_focus() {
    let mut panel = FinderPanel::with(None, FakeScanner::ok(), clock);
    press(
        &mut panel,
        KeyCode::Char('a'),
        KeyModifiers::NONE,
        Focus::Sidebar,
    );
    assert_eq!(panel.finder.query, "");
    press(
        &mut panel,
        KeyCode::Char('a'),
        KeyModifiers::NONE,
        Focus::Work,
    );
    assert_eq!(panel.finder.query, "a");
    press(&mut panel, KeyCode::Enter, KeyModifiers::NONE, Focus::Work);
    press(&mut panel, KeyCode::Tab, KeyModifiers::NONE, Focus::Work);
    assert_eq!(panel.finder.query, "a");
}

#[test]
fn escape_clears_and_then_gives_the_focus_back_once() {
    let mut panel = FinderPanel::with(None, FakeScanner::ok(), clock);
    type_in(&mut panel, "ab");
    press(&mut panel, KeyCode::Esc, KeyModifiers::NONE, Focus::Work);
    assert!(!panel.take_focus_release());
    press(&mut panel, KeyCode::Esc, KeyModifiers::NONE, Focus::Work);
    assert!(panel.take_focus_release());
    assert!(!panel.take_focus_release());
}

/// Runs the job of the panel and gives its messages to the panel, until `done` is so or nothing more comes.
struct Wired {
    updates: mpsc::Receiver<Update>,
}

impl Wired {
    fn start(panel: &mut FinderPanel) -> Self {
        let (tx, updates) = mpsc::channel(64);
        for job in panel.on_open() {
            tokio::spawn(job.into_future(tx.clone()));
        }
        Self { updates }
    }

    async fn until(&mut self, panel: &mut FinderPanel, done: impl Fn(&FinderPanel) -> bool) {
        while !done(panel) {
            let update = tokio::time::timeout(Duration::from_secs(30), self.updates.recv())
                .await
                .expect("the job said nothing")
                .expect("the job ended");
            panel.apply_to(update.panel, update.message);
        }
    }
}

#[tokio::test(start_paused = true)]
async fn from_the_keys_to_a_path_on_the_clipboard_and_back_through_the_changes_of_the_disk() {
    let place = Place::new();
    let report = place.file("docs/report.txt");
    place.file("docs/notes.txt");
    place.write(&[
        "docs/",
        "docs/report.txt",
        "docs/notes.txt",
        "other/report-old.txt",
    ]);
    let scanner = FakeScanner::ok();
    let mut panel = panel_in(&place, scanner.clone());
    let mut job = Wired::start(&mut panel);
    job.until(&mut panel, |p| {
        matches!(p.finder.index, IndexState::Ready(_))
    })
    .await;

    type_in(&mut panel, "report");
    job.until(&mut panel, |p| p.finder.rows.len() == 2).await;
    assert_eq!(panel.finder.rows[0].path, "docs/report.txt");
    assert_eq!(panel.finder.rows[1].path, "other/report-old.txt");

    ctrl(&mut panel, 'y');
    job.until(&mut panel, |p| p.finder.notice.is_some()).await;
    assert_eq!(panel.take_clipboard().as_deref(), report.to_str());
    assert_eq!(panel.take_clipboard(), None);

    // The file goes: it is looked at again, and it is not offered.
    std::fs::remove_file(&report).unwrap();
    ctrl(&mut panel, 'y');
    job.until(&mut panel, |p| {
        p.finder.notice == Some(crate::state::Notice::Gone)
    })
    .await;
    assert_eq!(panel.take_clipboard(), None);

    // The second one was never made on disk: the same.
    press(&mut panel, KeyCode::Down, KeyModifiers::NONE, Focus::Work);
    ctrl(&mut panel, 'y');
    job.until(&mut panel, |p| {
        p.finder.notice == Some(crate::state::Notice::Gone)
    })
    .await;
    assert_eq!(panel.take_clipboard(), None);

    ctrl(&mut panel, 'r');
    job.until(&mut panel, |p| p.finder.scanning).await;
    assert_eq!(scanner.times(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_pass_that_ends_makes_the_results_come_again_without_a_key() {
    let place = Place::new();
    place.write(&["old/thing.txt"]);
    let folder = place.plan.folder.clone();
    let scanner = FakeScanner::doing(move || {
        std::thread::sleep(Duration::from_millis(20));
        let index = crate::testing::index(&["new/thing.txt", "new/other-thing.txt"]);
        sysdeck_finder_index::write_atomic(&folder, &index).unwrap();
    });
    let mut panel = panel_in(&place, scanner);
    let mut job = Wired::start(&mut panel);
    job.until(&mut panel, |p| {
        matches!(p.finder.index, IndexState::Ready(_))
    })
    .await;
    type_in(&mut panel, "thing");
    job.until(&mut panel, |p| p.finder.rows.len() == 1).await;
    ctrl(&mut panel, 'r');
    job.until(&mut panel, |p| p.finder.rows.len() == 2).await;
    assert!(!panel.finder.scanning);
}

#[tokio::test]
async fn without_a_home_the_panel_says_so_and_keeps_working() {
    let mut panel = FinderPanel::with(None, FakeScanner::ok(), clock);
    let mut job = Wired::start(&mut panel);
    job.until(&mut panel, |p| p.finder.index == IndexState::NoHome)
        .await;
    type_in(&mut panel, "x");
    assert!(panel.finder.rows.is_empty());
}

#[test]
fn it_draws_inside_the_area_it_is_given() {
    use ratatui::{Terminal, backend::TestBackend};
    let mut panel = FinderPanel::with(None, FakeScanner::ok(), clock);
    type_in(&mut panel, "abc");
    let mut terminal = Terminal::new(TestBackend::new(40, 6)).unwrap();
    terminal
        .draw(|frame| panel.draw(frame, frame.area()))
        .unwrap();
    let first: String = (0..40)
        .map(|x| terminal.backend().buffer()[(x, 0)].symbol().to_owned())
        .collect();
    assert!(first.starts_with("> abc"), "{first:?}");
}

#[test]
fn the_clock_of_the_panel_is_the_real_one() {
    assert!(now_seconds() > 1_700_000_000);
    let first = now_seconds();
    assert!(now_seconds() >= first);
}

#[tokio::test(start_paused = true)]
async fn enter_offers_the_path_to_show_in_files_if_it_is_still_there() {
    let place = Place::new();
    let report = place.file("docs/report.txt");
    place.write(&["docs/report.txt"]);
    let mut panel = panel_in(&place, FakeScanner::ok());
    let mut job = Wired::start(&mut panel);
    job.until(&mut panel, |p| {
        matches!(p.finder.index, IndexState::Ready(_))
    })
    .await;
    type_in(&mut panel, "report");
    job.until(&mut panel, |p| p.finder.rows.len() == 1).await;

    press(&mut panel, KeyCode::Enter, KeyModifiers::NONE, Focus::Work);
    let shown = loop {
        if let Some(path) = panel.take_reveal() {
            break path;
        }
        let update = job.updates.recv().await.expect("the job ended");
        panel.apply_to(update.panel, update.message);
    };
    assert_eq!(Some(shown.as_path()), Some(report.as_path()));
    assert_eq!(panel.take_reveal(), None);
    assert_eq!(panel.take_clipboard(), None, "showing is not copying");
}
