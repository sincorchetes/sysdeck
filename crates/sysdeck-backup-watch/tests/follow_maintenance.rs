//! What the loop does with the word of the maintenance: it is published with the rest, a change of it alone
//! is signalled, and it is told through the files of the user like the other troubles.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::{Arc, Mutex};

use common::{Answers, Told as Said, summary};
use sysdeck_backup_watch::{
    follow::Follower,
    notices::Notices,
    service::{Published, Shared},
    settings::Fixed,
    told::{Store, Told},
};
use sysdeck_core::{
    backup_notices::BackupNotices,
    backups::summary::{Health, Maintenance, Summary},
};
use sysdeck_testutil::TempDir;
use tokio::sync::mpsc::unbounded_channel;

const NOW: u64 = 1_800_000_000;

fn with(health: Health, maintenance: Maintenance) -> Summary {
    Summary {
        maintenance,
        ..summary(health)
    }
}

#[tokio::test]
async fn a_change_of_the_maintenance_alone_is_signalled_and_a_failed_one_is_told_and_kept() {
    let dir = TempDir::new("follow-maintenance");
    let answers = Answers::new(vec![
        Some(with(Health::Ok, Maintenance::Ok)),
        Some(with(Health::Error, Maintenance::Failed)),
        Some(with(Health::Error, Maintenance::Failed)),
    ]);
    let said = Arc::new(Said::default());
    let published: Shared = Arc::new(Mutex::new(Published::default()));
    let (to_the_bus, mut changes) = unbounded_channel();
    let mut follower = Follower {
        asks: answers,
        published: published.clone(),
        changes: to_the_bus,
        say: said.clone(),
        settings: Arc::new(Fixed(BackupNotices::default())),
        store: Store::in_folder(dir.path()),
        notices: Notices::default(),
        told: Told::default(),
    };
    follower.step(NOW).await;
    while changes.try_recv().is_ok() {}
    assert!(said.0.lock().unwrap().is_empty(), "all is well");
    follower.step(NOW + 60).await;
    assert!(
        changes.try_recv().is_ok(),
        "only the maintenance and the health changed"
    );
    assert_eq!(
        published.lock().unwrap().summary.maintenance,
        Maintenance::Failed
    );
    assert_eq!(said.0.lock().unwrap().len(), 1, "told once");
    follower.step(NOW + 120).await;
    assert_eq!(
        said.0.lock().unwrap().len(),
        1,
        "and not again within the day"
    );
    assert_eq!(
        Store::in_folder(dir.path()).load().integrity,
        Some(NOW + 60),
        "the day is kept for a service that starts anew"
    );
}
