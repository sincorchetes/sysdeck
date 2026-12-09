use serde_json::json;
use sysdeck_panel::Outbox;
use tokio::sync::mpsc;

use super::*;
use crate::screens::testing::{FakeNiri, TempDir, desk_screen};

fn worker(fake: &FakeNiri, folder: &TempDir) -> Worker {
    let (sender, _updates) = mpsc::channel(8);
    Worker {
        compositor: Arc::new(fake.client()),
        saved_in: Some(folder.path().join("outputs.kdl")),
        out: Outbox::new(ID, sender),
    }
}

fn bigger() -> Command {
    let mut settings = desk_screen().now;
    settings.scale = Some(2.0);
    Command::Try {
        name: "DP-1".into(),
        settings,
    }
}

fn last_scale(fake: &FakeNiri) -> serde_json::Value {
    let asked = fake.asked();
    let scales = asked.iter().rev();
    let found = scales
        .filter_map(|r| r["Output"]["action"]["Scale"]["scale"]["Specific"].as_f64())
        .next();
    json!(found)
}

#[tokio::test]
async fn a_change_nobody_keeps_is_put_back() {
    let (fake, folder) = (FakeNiri::start(), TempDir::new());
    let worker = worker(&fake, &folder);
    let mut trial = None;
    let started = worker.step(&mut trial, Some(bigger())).await;
    assert_eq!(started, Some(Message::Trial(TRIAL_SECONDS)));
    for left in (1..TRIAL_SECONDS).rev() {
        assert_eq!(
            worker.step(&mut trial, None).await,
            Some(Message::Trial(left))
        );
    }
    assert_eq!(worker.step(&mut trial, None).await, Some(Message::PutBack));
    assert_eq!(last_scale(&fake), json!(1.0));
    assert!(!folder.path().join("outputs.kdl").exists());
}

#[tokio::test]
async fn only_a_kept_change_is_saved() {
    let (fake, folder) = (FakeNiri::start(), TempDir::new());
    let worker = worker(&fake, &folder);
    let mut trial = None;
    worker.step(&mut trial, Some(bigger())).await;
    let kept = worker.step(&mut trial, Some(Command::Keep)).await;
    assert_eq!(kept, Some(Message::Kept));
    let saved = std::fs::read_to_string(folder.path().join("outputs.kdl")).unwrap();
    assert!(saved.contains("scale 2"), "{saved}");
    assert_eq!(last_scale(&fake), json!(2.0));
}

#[tokio::test]
async fn the_only_monitor_is_not_turned_off() {
    let (fake, folder) = (FakeNiri::start(), TempDir::new());
    let mut settings = desk_screen().now;
    settings.on = false;
    let off = Command::Try {
        name: "DP-1".into(),
        settings,
    };
    let mut trial = None;
    let answer = worker(&fake, &folder).step(&mut trial, Some(off)).await;
    assert!(matches!(answer, Some(Message::Failed(_))));
    assert!(fake.asked().is_empty());
}
