use std::sync::Arc;

use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};
use sysdeck_panel::{Focus, Job, PanelView};
use tokio::sync::mpsc;

use super::BackupsPanel;
use crate::{
    fake::{Fake, listing},
    model::{Delivered, Entry, Kind, Snapshot},
};

pub(super) const SNAP: &str = "aaaa";

pub(super) fn snapshot() -> Snapshot {
    Snapshot {
        id: SNAP.into(),
        time: 1_700_000_000,
        host: "thehost".into(),
        source: "/data".into(),
        paths: 1,
    }
}

pub(super) fn entry(kind: Kind, name: &str, id: &str) -> Entry {
    Entry {
        kind,
        size: 2048,
        id: id.into(),
        name: name.into(),
    }
}

pub(super) fn fake() -> Arc<Fake> {
    let fake = Arc::new(Fake::new());
    *fake.snapshots.lock().unwrap() = Ok(listing(vec![snapshot()]));
    fake.trees.lock().unwrap().insert(
        "/".into(),
        Ok(listing(vec![
            entry(Kind::Folder, "docs", "d1"),
            entry(Kind::File, "my notes.txt", "f1"),
            entry(Kind::Special, "pipe", ""),
        ])),
    );
    fake
}

pub(super) fn screen(panel: &mut BackupsPanel) -> String {
    rust_i18n::set_locale("en-US");
    let mut terminal = Terminal::new(TestBackend::new(130, 14)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    terminal.backend().to_string()
}

/// Runs the jobs that ask something (the one that marks the seconds is not run) and gives their
/// answers to the panel.
async fn settle(panel: &mut BackupsPanel, mut jobs: Vec<Job>) {
    jobs.truncate(1);
    for job in jobs {
        let (tx, mut rx) = mpsc::channel(8);
        job.into_future(tx).await;
        while let Ok(update) = rx.try_recv() {
            panel.apply(update.message);
        }
    }
}

pub(super) async fn key(panel: &mut BackupsPanel, code: KeyCode) -> usize {
    let jobs = panel.handle_key(code, Focus::Work);
    let count = jobs.len();
    settle(panel, jobs).await;
    count
}

pub(super) async fn opened(fake: &Arc<Fake>) -> BackupsPanel {
    let mut panel = BackupsPanel::new(fake.clone());
    let jobs = panel.on_open();
    settle(&mut panel, jobs).await;
    panel
}

#[tokio::test]
async fn opening_reads_the_snapshots_and_shows_them() {
    let fake = fake();
    let mut panel = opened(&fake).await;
    let seen = screen(&mut panel);
    assert!(seen.contains("thehost") && seen.contains("/data"), "{seen}");
    assert_eq!(*fake.calls.lock().unwrap(), ["snapshots"]);
}

#[tokio::test]
async fn it_goes_into_a_snapshot_and_a_folder_and_back() {
    let fake = fake();
    fake.trees.lock().unwrap().insert(
        "/docs".into(),
        Ok(listing(vec![entry(Kind::File, "in.txt", "f2")])),
    );
    let mut panel = opened(&fake).await;
    key(&mut panel, KeyCode::Enter).await;
    let seen = screen(&mut panel);
    assert!(
        seen.contains("docs") && seen.contains("my notes.txt") && seen.contains("2.0 KiB"),
        "{seen}"
    );
    key(&mut panel, KeyCode::Enter).await;
    assert!(screen(&mut panel).contains("in.txt"));
    assert!(
        screen(&mut panel).contains("/docs"),
        "the way is in the first line"
    );
    key(&mut panel, KeyCode::Backspace).await;
    assert!(
        screen(&mut panel).contains("my notes.txt"),
        "back where it was, with no new reading"
    );
    assert_eq!(fake.calls.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn a_restore_is_asked_pinned_and_says_where_it_went() {
    let fake = fake();
    *fake.restore.lock().unwrap() = Ok(Delivered {
        folders: 1,
        files: 2,
        bytes: 4096,
        adjusted: 3,
        folder: "/var/lib/sysdeck-backup-restore/1000/00000000000000ab".into(),
    });
    let mut panel = opened(&fake).await;
    key(&mut panel, KeyCode::Enter).await;
    key(&mut panel, KeyCode::Down).await;
    assert_eq!(
        key(&mut panel, KeyCode::Char('r')).await,
        0,
        "asking sends nothing"
    );
    assert!(
        panel.captures_text(),
        "every key is the answer while it waits"
    );
    let question = screen(&mut panel);
    assert!(
        question.contains("Restore \"my notes.txt\"") && question.contains("Nothing is replaced"),
        "{question}"
    );
    assert_eq!(
        key(&mut panel, KeyCode::Char('y')).await,
        2,
        "the restore and the seconds"
    );
    let done = screen(&mut panel);
    assert!(
        done.contains("Restored \"my notes.txt\"") && done.contains("00000000000000ab"),
        "{done}"
    );
    assert!(done.contains("3 items were left out"), "{done}");
    let pins = fake.restored.lock().unwrap().clone();
    assert_eq!(pins.len(), 1);
    assert_eq!(
        (
            pins[0].snapshot.as_str(),
            pins[0].path.as_str(),
            pins[0].id.as_str()
        ),
        (SNAP, "/my notes.txt", "f1")
    );
    assert!(!panel.captures_text());
}

#[tokio::test]
async fn any_other_key_is_no_and_nothing_is_sent() {
    let fake = fake();
    let mut panel = opened(&fake).await;
    key(&mut panel, KeyCode::Enter).await;
    key(&mut panel, KeyCode::Down).await;
    for answer in [
        KeyCode::Char('n'),
        KeyCode::Esc,
        KeyCode::Char('q'),
        KeyCode::Enter,
    ] {
        key(&mut panel, KeyCode::Char('r')).await;
        assert_eq!(key(&mut panel, answer).await, 0);
    }
    assert!(fake.restored.lock().unwrap().is_empty());
}

#[tokio::test]
async fn what_is_read_while_the_question_waits_does_not_change_what_is_sent() {
    let fake = fake();
    let mut panel = opened(&fake).await;
    key(&mut panel, KeyCode::Enter).await;
    key(&mut panel, KeyCode::Down).await;
    key(&mut panel, KeyCode::Char('r')).await;
    let late = crate::jobs::Reply::Tree {
        snapshot: SNAP.into(),
        path: "/".into(),
        read: Ok(listing(vec![entry(Kind::File, "my notes.txt", "OTHER")])),
    };
    panel.apply(Box::new(late));
    key(&mut panel, KeyCode::Char('y')).await;
    assert_eq!(fake.restored.lock().unwrap()[0].id, "f1");
}
