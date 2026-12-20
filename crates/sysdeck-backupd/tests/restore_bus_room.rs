//! The restore on a private bus, the second half: what each word of the class becomes, and the room.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[macro_use]
mod restore_rig;

use std::sync::Arc;
use std::time::Duration;

use restore_rig::{ID, Machine, SNAP, error_name, restore, rig};
use sysdeck_backup_wire::RestoreFailure;
use sysdeck_backupd::runs::Unreachable;
use tokio::sync::Notify;

#[tokio::test(flavor = "multi_thread")]
async fn each_word_of_the_class_is_the_name_of_an_error_and_a_class_that_is_not_there_is_unavailable()
 {
    for (answer, name) in [
        (Ok(Err(RestoreFailure::Refused)), "Refused"),
        (Ok(Err(RestoreFailure::Changed)), "Changed"),
        (Ok(Err(RestoreFailure::Missing)), "Missing"),
        (Ok(Err(RestoreFailure::Limit)), "Limit"),
        (Ok(Err(RestoreFailure::NoSpace)), "NoSpace"),
        (Ok(Err(RestoreFailure::Busy)), "Busy"),
        (Ok(Err(RestoreFailure::Failed)), "Failed"),
        (Err(Unreachable), "Unavailable"),
    ] {
        let mut machine = Machine::new();
        machine.restore = answer;
        let rig = rig(machine, Ok(()), None).await;
        let got = error_name(restore(&rig, SNAP, "/", ID).await);
        assert_eq!(got, format!("org.sysdeck.Backups1.Error.{name}"));
        let line = rig.lines.0.lock().unwrap().join("\n");
        assert!(line.contains(&name.to_lowercase()), "{name}: {line}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn one_restore_for_each_person_is_busy_at_once_and_the_place_is_given_back() {
    let (begun, release) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    let mut machine = Machine::new();
    machine.hold = Some((Arc::clone(&begun), Arc::clone(&release)));
    let rig = Arc::new(rig(machine, Ok(()), None).await);
    let first = {
        let rig = Arc::clone(&rig);
        tokio::spawn(async move { restore(&rig, SNAP, "/", ID).await.map(|_| ()) })
    };
    tokio::time::timeout(Duration::from_secs(10), begun.notified())
        .await
        .unwrap();
    let began = std::time::Instant::now();
    assert_eq!(
        error_name(restore(&rig, SNAP, "/other", ID).await),
        "org.sysdeck.Backups1.Error.Busy"
    );
    assert!(
        began.elapsed() < Duration::from_secs(2),
        "nobody waits in a queue"
    );
    release.notify_one();
    assert!(first.await.unwrap().is_ok());
    let again = {
        let rig = Arc::clone(&rig);
        tokio::spawn(async move { restore(&rig, SNAP, "/", ID).await.map(|_| ()) })
    };
    tokio::time::timeout(Duration::from_secs(10), begun.notified())
        .await
        .unwrap();
    release.notify_one();
    assert!(
        again.await.unwrap().is_ok(),
        "the place was given back, and a restore went on"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restore_that_fails_gives_its_place_back_too() {
    let mut machine = Machine::new();
    machine.restore = Ok(Err(RestoreFailure::Changed));
    let rig = rig(machine, Ok(()), None).await;
    for _ in 0..3 {
        assert_eq!(
            error_name(restore(&rig, SNAP, "/", ID).await),
            "org.sysdeck.Backups1.Error.Changed"
        );
    }
}
