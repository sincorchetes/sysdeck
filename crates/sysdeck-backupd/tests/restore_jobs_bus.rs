//! The jobs on a private bus: a restore that is begun and asked about, its progress, its end and its
//! cancel, with the place held until the class is gone and what is written down once.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[macro_use]
mod restore_rig;

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use restore_rig::{ID, Machine, Rig, SNAP, error_name, rig};
use sysdeck_authz::AuthError;
use sysdeck_backup_wire::{Progress, RestoreFailure};
use sysdeck_core::backups::BACKUPS_RESTORE_ROOT;
use tokio::sync::Notify;

type Status = (String, u64, u64, HashMap<String, u64>, String, String);

async fn start(rig: &Rig) -> Result<String, String> {
    call!(rig, "StartRestore", (SNAP, "/", ID, false))
        .map(|reply| reply.body().deserialize::<String>().unwrap())
        .map_err(|error| error_name(Err(error)))
}

async fn status(rig: &Rig, job: &str) -> Result<Status, String> {
    call!(rig, "RestoreStatus", (job,))
        .map(|reply| reply.body().deserialize::<Status>().unwrap())
        .map_err(|error| error_name(Err(error)))
}

async fn cancel(rig: &Rig, job: &str) -> Result<String, String> {
    call!(rig, "CancelRestore", (job,))
        .map(|reply| reply.body().deserialize::<String>().unwrap())
        .map_err(|error| error_name(Err(error)))
}

/// Waits until the job says `state`.
async fn until(rig: &Rig, job: &str, state: &str) -> Status {
    for _ in 0..500 {
        let now = status(rig, job).await.unwrap();
        if now.0 == state {
            return now;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the job never said {state}");
}

fn held() -> (Machine, Arc<Notify>, Arc<Notify>) {
    let (begun, release) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    let mut machine = Machine::new();
    machine.hold = Some((Arc::clone(&begun), Arc::clone(&release)));
    (machine, begun, release)
}

fn ends(rig: &Rig) -> Vec<String> {
    let lines = rig.lines.0.lock().unwrap();
    lines
        .iter()
        .filter(|l| l.contains(" ended: "))
        .cloned()
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restore_is_begun_and_asked_about_until_it_is_done() {
    let mut machine = Machine::new();
    machine.progress = vec![Progress {
        files: 2,
        bytes: 20,
    }];
    let rig = rig(machine, Ok(()), None).await;
    let job = start(&rig).await.unwrap();
    assert_eq!(job.len(), 16);
    let done = until(&rig, &job, "done").await;
    assert_eq!((done.1, done.2), (3, 9), "the counts of the end");
    assert_eq!(done.3["files"], 3);
    assert_eq!(done.4, format!("{BACKUPS_RESTORE_ROOT}/{}/{job}", rig.uid));
    assert_eq!(done.5, "");
    let seen = rig.machine.seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 1);
    assert_eq!(ends(&rig).len(), 1, "{:?}", rig.lines.0.lock().unwrap());
    assert!(ends(&rig)[0].contains("done, files 3 bytes 9"));
}

#[tokio::test(flavor = "multi_thread")]
async fn while_it_goes_it_says_running_and_what_is_written() {
    let (mut machine, begun, release) = held();
    machine.progress = vec![Progress {
        files: 5,
        bytes: 50,
    }];
    let rig = rig(machine, Ok(()), None).await;
    let job = start(&rig).await.unwrap();
    tokio::time::timeout(Duration::from_secs(10), begun.notified())
        .await
        .unwrap();
    let running = status(&rig, &job).await.unwrap();
    assert_eq!(running.0, "running");
    assert_eq!((running.1, running.2), (5, 50), "what the class had said");
    assert!(running.3.is_empty() && running.4.is_empty() && running.5.is_empty());
    release.notify_one();
    let done = until(&rig, &job, "done").await;
    assert_eq!((done.1, done.2), (3, 9));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failure_is_its_word_and_the_job_ends_failed() {
    let mut machine = Machine::new();
    machine.restore = Ok(Err(RestoreFailure::NoSpace));
    let rig = rig(machine, Ok(()), None).await;
    let job = start(&rig).await.unwrap();
    let failed = until(&rig, &job, "failed").await;
    assert_eq!(failed.5, "nospace");
    assert!(ends(&rig)[0].contains("nospace"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_class_that_is_not_there_is_unavailable_in_the_job() {
    let mut machine = Machine::new();
    machine.restore = Err(sysdeck_backupd::runs::Unreachable);
    let rig = rig(machine, Ok(()), None).await;
    let job = start(&rig).await.unwrap();
    assert_eq!(until(&rig, &job, "failed").await.5, "unavailable");
}

#[tokio::test(flavor = "multi_thread")]
async fn stopping_it_says_cancelling_and_the_place_is_kept_until_the_class_is_gone() {
    let (mut machine, begun, _release) = held();
    machine.linger = Duration::from_millis(600);
    let cancelled = Arc::clone(&machine.cancelled);
    let rig = rig(machine, Ok(()), None).await;
    let job = start(&rig).await.unwrap();
    tokio::time::timeout(Duration::from_secs(10), begun.notified())
        .await
        .unwrap();
    assert_eq!(cancel(&rig, &job).await.unwrap(), "cancelling");
    assert_eq!(status(&rig, &job).await.unwrap().0, "cancelling");
    assert_eq!(
        start(&rig).await.unwrap_err(),
        "org.sysdeck.Backups1.Error.Busy",
        "the class is still being waited for: its place is not free"
    );
    until(&rig, &job, "cancelled").await;
    assert_eq!(cancelled.load(Ordering::SeqCst), 1);
    let again = start(&rig).await;
    assert!(again.is_ok(), "now there is a place: {again:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_stop_and_a_stop_after_the_end_change_nothing_and_say_nothing_more() {
    let (mut machine, begun, release) = held();
    machine.linger = Duration::from_millis(100);
    let rig = rig(machine, Ok(()), None).await;
    let job = start(&rig).await.unwrap();
    tokio::time::timeout(Duration::from_secs(10), begun.notified())
        .await
        .unwrap();
    assert_eq!(cancel(&rig, &job).await.unwrap(), "cancelling");
    assert_eq!(
        cancel(&rig, &job).await.unwrap(),
        "cancelling",
        "the second does nothing"
    );
    until(&rig, &job, "cancelled").await;
    assert_eq!(
        cancel(&rig, &job).await.unwrap(),
        "cancelled",
        "after the end it says how it ended"
    );
    assert_eq!(status(&rig, &job).await.unwrap().0, "cancelled");
    assert_eq!(
        ends(&rig).len(),
        1,
        "one line for the end, whatever the stops"
    );
    assert!(ends(&rig)[0].contains("cancelled"));
    release.notify_one();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_after_it_was_done_leaves_it_done() {
    let rig = rig(Machine::new(), Ok(()), None).await;
    let job = start(&rig).await.unwrap();
    until(&rig, &job, "done").await;
    assert_eq!(cancel(&rig, &job).await.unwrap(), "done");
    assert_eq!(status(&rig, &job).await.unwrap().0, "done");
    assert_eq!(ends(&rig).len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_place_is_given_back_once_when_it_ends_and_another_may_begin() {
    let (machine, begun, release) = held();
    let rig = rig(machine, Ok(()), None).await;
    let job = start(&rig).await.unwrap();
    tokio::time::timeout(Duration::from_secs(10), begun.notified())
        .await
        .unwrap();
    assert_eq!(
        start(&rig).await.unwrap_err(),
        "org.sysdeck.Backups1.Error.Busy"
    );
    release.notify_one();
    until(&rig, &job, "done").await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    let next = start(&rig).await.unwrap();
    assert_ne!(next, job);
    tokio::time::timeout(Duration::from_secs(10), begun.notified())
        .await
        .unwrap();
    release.notify_one();
    until(&rig, &next, "done").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_not_a_job_or_not_yours_is_not_there() {
    let rig = rig(Machine::new(), Ok(()), None).await;
    assert_eq!(
        status(&rig, "0000000000000abc").await.unwrap_err(),
        "org.sysdeck.Backups1.Error.Missing"
    );
    assert_eq!(
        cancel(&rig, "0000000000000abc").await.unwrap_err(),
        "org.sysdeck.Backups1.Error.Missing"
    );
    for bad in [
        "",
        "abc",
        "ABCDEF0123456789",
        "00000000000000zz",
        "000000000000000000",
    ] {
        assert_eq!(
            status(&rig, bad).await.unwrap_err(),
            "org.sysdeck.Backups1.Error.Refused",
            "{bad:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_refused_to_begin_makes_no_job_and_asks_the_class_nothing() {
    let rig = rig(Machine::new(), Err(AuthError::NotAuthorized), None).await;
    assert!(start(&rig).await.is_err());
    assert!(rig.machine.seen.lock().unwrap().is_empty());
    let bad = call!(rig, "StartRestore", ("short", "/", ID, false));
    assert_eq!(error_name(bad), "org.sysdeck.Backups1.Error.Refused");
}

#[tokio::test(flavor = "multi_thread")]
async fn beginning_and_stopping_are_written_down_without_a_path() {
    let (machine, begun, release) = held();
    let rig = rig(machine, Ok(()), None).await;
    let job = start(&rig).await.unwrap();
    tokio::time::timeout(Duration::from_secs(10), begun.notified())
        .await
        .unwrap();
    cancel(&rig, &job).await.unwrap();
    release.notify_one();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let text = rig.lines.0.lock().unwrap().join("\n");
    assert!(
        text.contains("backups restore start") && text.contains(&format!("job {job}")),
        "{text}"
    );
    assert!(text.contains("backups restore cancel"), "{text}");
    assert!(!text.contains("my docs"), "no path: {text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_that_breaks_still_ends_its_job_and_gives_the_place_back() {
    let mut machine = Machine::new();
    machine.explode = true;
    let rig = rig(machine, Ok(()), None).await;
    let job = start(&rig).await.unwrap();
    let failed = until(&rig, &job, "failed").await;
    assert_eq!(failed.5, "failed");
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(start(&rig).await.is_ok(), "the place was given back");
}
