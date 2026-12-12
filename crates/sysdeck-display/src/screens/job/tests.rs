use sysdeck_monitors::read;
use sysdeck_panel::Outbox;
use tokio::sync::mpsc;

use super::*;
use crate::screens::testing::{TempDir, compositor_with_one_monitor, desk_screen};

fn worker(home: &TempDir) -> (Worker, sysdeck_monitors::Folders) {
    let (sender, _updates) = mpsc::channel(8);
    let (compositor, folders) = compositor_with_one_monitor(home);
    let worker = Worker {
        compositor: Arc::new(compositor),
        out: Outbox::new(ID, sender),
    };
    (worker, folders)
}

fn bigger() -> Command {
    let mut settings = desk_screen().now;
    settings.scale = Some(2.0);
    Command::Try {
        name: "DP-1".into(),
        settings,
    }
}

/// The scale last asked of `DP-1` in a file.
fn scale_in(path: &std::path::Path) -> Option<u16> {
    read(path)
        .unwrap()
        .first()
        .and_then(|entry| entry.wish.scale)
}

#[tokio::test]
async fn a_change_nobody_keeps_is_put_back() {
    let home = TempDir::new();
    let (worker, folders) = worker(&home);
    let mut trial = None;
    let started = worker.step(&mut trial, Some(bigger())).await;
    assert_eq!(started, Some(Message::Trial(TRIAL_SECONDS)));
    assert_eq!(scale_in(&folders.trial()), Some(200));
    for left in (1..TRIAL_SECONDS).rev() {
        assert_eq!(
            worker.step(&mut trial, None).await,
            Some(Message::Trial(left))
        );
    }
    assert_eq!(worker.step(&mut trial, None).await, Some(Message::PutBack));
    // What it was: nothing chosen, and nothing saved.
    assert_eq!(scale_in(&folders.trial()), None);
    assert!(!folders.saved().exists());
}

#[tokio::test]
async fn only_a_kept_change_is_saved() {
    let home = TempDir::new();
    let (worker, folders) = worker(&home);
    let mut trial = None;
    worker.step(&mut trial, Some(bigger())).await;
    let kept = worker.step(&mut trial, Some(Command::Keep)).await;
    assert_eq!(kept, Some(Message::Kept));
    assert_eq!(scale_in(&folders.saved()), Some(200));
    // The trial is over, so there is nothing left to forget.
    assert!(!folders.trial().exists());
}

#[tokio::test]
async fn the_only_monitor_is_not_turned_off() {
    let home = TempDir::new();
    let (worker, folders) = worker(&home);
    let mut settings = desk_screen().now;
    settings.on = false;
    let off = Command::Try {
        name: "DP-1".into(),
        settings,
    };
    let mut trial = None;
    let answer = worker.step(&mut trial, Some(off)).await;
    assert!(matches!(answer, Some(Message::Failed(_))));
    assert!(!folders.trial().exists());
}
