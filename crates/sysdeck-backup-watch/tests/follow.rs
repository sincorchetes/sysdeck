//! The loop: ask, publish, tell, and how long to wait.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::{Arc, Mutex};

use common::{Answers, Told as Said, summary};
use sysdeck_backup_watch::{
    follow::{Follower, GOING, REST},
    notices::Notices,
    service::{Published, Shared},
    settings::Fixed,
    told::{DAY, Store, Told},
};
use sysdeck_core::{
    backup_notices::BackupNotices,
    backups::summary::{Health, Summary},
};
use sysdeck_testutil::TempDir;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

const NOW: u64 = 1_800_000_000;

struct Rig {
    _dir: TempDir,
    follower: Follower,
    answers: Arc<Answers>,
    said: Arc<Said>,
    published: Shared,
    changes: UnboundedReceiver<()>,
}

fn rig(answers: Vec<Option<Summary>>, choices: BackupNotices) -> Rig {
    let dir = TempDir::new("follow");
    let answers = Answers::new(answers);
    let said = Arc::new(Said::default());
    let published: Shared = Arc::new(Mutex::new(Published::default()));
    let (to_the_bus, changes) = unbounded_channel();
    let follower = Follower {
        asks: answers.clone(),
        published: published.clone(),
        changes: to_the_bus,
        say: said.clone(),
        settings: Arc::new(Fixed(choices)),
        store: Store::in_folder(dir.path()),
        notices: Notices::default(),
        told: Told::default(),
    };
    Rig {
        _dir: dir,
        follower,
        answers,
        said,
        published,
        changes,
    }
}

fn running() -> Summary {
    Summary {
        health: Health::Ok,
        running: true,
        ..summary(Health::Ok)
    }
}

fn failing() -> Summary {
    Summary {
        failing: 1,
        ..summary(Health::Error)
    }
}

fn heard(rig: &mut Rig) -> usize {
    let mut n = 0;
    while rig.changes.try_recv().is_ok() {
        n += 1;
    }
    n
}

#[tokio::test]
async fn what_the_service_says_is_published_and_a_change_is_signalled_once() {
    let mut rig = rig(
        vec![
            Some(summary(Health::Ok)),
            Some(summary(Health::Ok)),
            Some(failing()),
        ],
        BackupNotices::default(),
    );
    rig.follower.step(NOW).await;
    assert_eq!(
        *rig.published.lock().unwrap(),
        Published {
            reachable: true,
            summary: summary(Health::Ok)
        }
    );
    assert_eq!(heard(&mut rig), 1, "it was not known, and now it is");
    rig.follower.step(NOW + 60).await;
    assert_eq!(heard(&mut rig), 0, "nothing changed");
    rig.follower.step(NOW + 120).await;
    assert_eq!(rig.published.lock().unwrap().summary, failing());
    assert_eq!(heard(&mut rig), 1);
}

#[tokio::test]
async fn a_service_that_does_not_answer_keeps_the_last_summary_and_says_it_is_not_current() {
    let mut rig = rig(
        vec![Some(failing()), None, Some(failing())],
        BackupNotices::default(),
    );
    rig.follower.step(NOW).await;
    heard(&mut rig);
    rig.follower.step(NOW + 60).await;
    assert_eq!(
        *rig.published.lock().unwrap(),
        Published {
            reachable: false,
            summary: failing()
        }
    );
    assert_eq!(heard(&mut rig), 1);
    rig.follower.step(NOW + 120).await;
    assert!(rig.published.lock().unwrap().reachable);
    assert_eq!(heard(&mut rig), 1, "and it is again");
    let mut never = self::rig(vec![None], BackupNotices::default());
    never.follower.step(NOW).await;
    assert_eq!(*never.published.lock().unwrap(), Published::default());
    assert_eq!(heard(&mut never), 0, "it was not known and it still is not");
}

#[tokio::test]
async fn it_asks_every_five_seconds_while_a_run_goes_and_every_minute_otherwise() {
    let mut rig = rig(
        vec![
            Some(summary(Health::Ok)),
            Some(running()),
            None,
            Some(running()),
        ],
        BackupNotices::default(),
    );
    assert_eq!(rig.follower.step(NOW).await, REST);
    assert_eq!(rig.follower.step(NOW).await, GOING);
    assert_eq!(
        rig.follower.step(NOW).await,
        REST,
        "a service that does not answer is not a run that goes"
    );
    assert_eq!(rig.follower.step(NOW).await, GOING);
    assert_eq!(*rig.answers.asked.lock().unwrap(), 4);
}

#[tokio::test]
async fn trouble_is_told_once_a_day_and_kept_so_that_a_restart_does_not_tell_it_again() {
    let mut rig = rig(vec![Some(failing())], BackupNotices::default());
    rig.follower.step(NOW).await;
    rig.follower.step(NOW + 60).await;
    assert_eq!(rig.said.0.lock().unwrap().len(), 1);
    assert_eq!(rig.said.0.lock().unwrap()[0].0, "Backup problem");
    assert_eq!(rig.follower.store.load().failing, Some(NOW), "it was kept");
    // A service that starts again reads what was kept and tells nothing within the day.
    rig.follower.told = rig.follower.store.load();
    rig.follower.notices = Notices::default();
    rig.follower.step(NOW + 3600).await;
    assert_eq!(rig.said.0.lock().unwrap().len(), 1);
    rig.follower.step(NOW + DAY).await;
    assert_eq!(rig.said.0.lock().unwrap().len(), 2);
    assert_eq!(rig.follower.store.load().failing, Some(NOW + DAY));
}

#[tokio::test]
async fn nothing_is_kept_when_nothing_was_told_and_nothing_is_told_when_nothing_answered() {
    let mut rig = rig(
        vec![Some(summary(Health::Ok)), None],
        BackupNotices::default(),
    );
    rig.follower.step(NOW).await;
    rig.follower.step(NOW + 60).await;
    assert!(rig.said.0.lock().unwrap().is_empty());
    assert!(!rig._dir.path().join("told").exists());
    let mut rig = self::rig(vec![Some(failing()), None], BackupNotices::default());
    rig.follower.step(NOW).await;
    rig.follower.step(NOW + DAY * 3).await;
    assert_eq!(
        rig.said.0.lock().unwrap().len(),
        1,
        "a service that is away tells nothing new"
    );
}

#[tokio::test]
async fn the_choices_of_the_user_are_read_at_each_step() {
    let off = BackupNotices {
        trouble: Some(false),
        success: None,
    };
    let mut rig = rig(vec![Some(failing())], off);
    rig.follower.step(NOW).await;
    assert!(rig.said.0.lock().unwrap().is_empty());
    rig.follower.settings = Arc::new(Fixed(BackupNotices::default()));
    rig.follower.step(NOW + 1).await;
    assert_eq!(rig.said.0.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_run_that_ends_well_is_told_when_chosen() {
    let on = BackupNotices {
        trouble: None,
        success: Some(true),
    };
    let done = Summary {
        running: false,
        ..running()
    };
    let mut rig = rig(vec![Some(running()), Some(done)], on);
    rig.follower.step(NOW).await;
    rig.follower.step(NOW + 5).await;
    let said = rig.said.0.lock().unwrap().clone();
    assert_eq!(said.len(), 1);
    assert_eq!(said[0].0, "Backup finished");
}

#[tokio::test]
async fn a_folder_that_cannot_be_written_does_not_stop_the_notice() {
    let mut rig = rig(vec![Some(failing())], BackupNotices::default());
    rig.follower.store = Store::in_folder(&rig._dir.path().join("none"));
    rig.follower.step(NOW).await;
    assert_eq!(rig.said.0.lock().unwrap().len(), 1);
}
