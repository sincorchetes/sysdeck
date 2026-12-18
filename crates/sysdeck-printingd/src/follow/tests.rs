use std::{sync::atomic::Ordering, time::Duration};

use sysdeck_ipp::{JobState, PrinterState};
use tokio::{sync::mpsc, time::timeout};

use super::*;
use crate::testing::{Fake, USER, job, printer};

fn fake() -> Fake {
    let fake = Fake::with(
        vec![
            printer("Office", PrinterState::Idle, &[]),
            printer("Home", PrinterState::Idle, &[]),
        ],
        vec![job(1, "a", "Office", JobState::Completed, &[])],
    );
    *fake.default.lock().unwrap() = Some("Home".into());
    fake
}

const QUICK: Pace = Pace {
    gap: Duration::from_millis(5),
    busy: Duration::from_millis(30),
    idle: Duration::from_secs(3600),
};

#[test]
fn a_read_has_the_printers_with_the_default_and_the_jobs_of_the_user() {
    let reading = read(&fake(), USER).unwrap();
    let names: Vec<_> = reading
        .printers
        .iter()
        .map(|row| (row.0.as_str(), row.3))
        .collect();
    assert_eq!(names, [("Office", false), ("Home", true)]);
    assert_eq!(reading.jobs.len(), 1);
}

#[test]
fn the_jobs_of_other_users_are_dropped_though_cupsd_was_asked_for_none() {
    let fake = fake();
    let mut theirs = job(2, "b", "Office", JobState::Pending, &[]);
    theirs.owner = sysdeck_ipp::SafeText::new("mallory", 255);
    fake.jobs.lock().unwrap().push(theirs);
    let ids: Vec<_> = read(&fake, USER)
        .unwrap()
        .jobs
        .iter()
        .map(|row| row.0)
        .collect();
    assert_eq!(ids, [1]);
}

#[test]
fn a_read_fails_whole_if_cups_does_not_answer() {
    let fake = fake();
    fake.down.store(true, Ordering::SeqCst);
    assert!(read(&fake, USER).is_none());
}

#[test]
fn a_refresh_keeps_what_was_read_and_says_what_changed() {
    let state = Mutex::new(State::default());
    let fake = fake();
    assert_eq!(
        refresh(&fake, USER, &state),
        Change {
            jobs: true,
            printers: true
        }
    );
    assert_eq!(refresh(&fake, USER, &state), Change::default());
    assert_eq!(state.lock().unwrap().list_printers().len(), 2);
}

async fn started(fake: Arc<Fake>, pace: Pace) -> (Arc<Notify>, mpsc::UnboundedReceiver<Change>) {
    let (changes, told) = mpsc::unbounded_channel();
    let wake = Arc::new(Notify::new());
    tokio::spawn(run(
        fake,
        USER.into(),
        Arc::new(Mutex::new(State::default())),
        wake.clone(),
        changes,
        pace,
    ));
    (wake, told)
}

async fn next(told: &mut mpsc::UnboundedReceiver<Change>, within: Duration) -> Option<Change> {
    timeout(within, told.recv()).await.ok().flatten()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_first_read_is_told_and_a_reason_makes_it_read_again() {
    let fake = Arc::new(fake());
    let (wake, mut told) = started(fake.clone(), QUICK).await;
    let first = next(&mut told, Duration::from_secs(5)).await.unwrap();
    assert!(first.jobs && first.printers);
    assert!(
        next(&mut told, Duration::from_millis(150)).await.is_none(),
        "idle waits for a reason"
    );
    fake.jobs
        .lock()
        .unwrap()
        .push(job(2, "b", "Home", JobState::Completed, &[]));
    wake.notify_one();
    let second = next(&mut told, Duration::from_secs(5)).await.unwrap();
    assert_eq!(
        second,
        Change {
            jobs: true,
            printers: false
        }
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn while_a_job_is_not_final_it_reads_without_a_reason() {
    let fake = Arc::new(fake());
    fake.jobs
        .lock()
        .unwrap()
        .push(job(2, "b", "Home", JobState::Processing, &[]));
    let (_wake, mut told) = started(fake.clone(), QUICK).await;
    next(&mut told, Duration::from_secs(5)).await.unwrap();
    fake.jobs.lock().unwrap()[1] = job(2, "b", "Home", JobState::Completed, &[]);
    let seen = next(&mut told, Duration::from_secs(5)).await.unwrap();
    assert!(seen.jobs);
}

#[tokio::test(flavor = "multi_thread")]
async fn it_ends_when_nobody_listens_any_more() {
    let fake = Arc::new(fake());
    let (changes, told) = mpsc::unbounded_channel();
    drop(told);
    let task = tokio::spawn(run(
        fake,
        USER.into(),
        Arc::new(Mutex::new(State::default())),
        Arc::new(Notify::new()),
        changes,
        QUICK,
    ));
    assert!(timeout(Duration::from_secs(5), task).await.is_ok());
}

#[test]
fn the_pace_is_one_a_second_five_while_busy_and_a_minute_when_idle() {
    let pace = Pace::default();
    assert_eq!(
        (pace.gap, pace.busy, pace.idle),
        (
            Duration::from_secs(1),
            Duration::from_secs(5),
            Duration::from_secs(60)
        )
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_goes_to_each_listener_and_it_ends_when_none_is_left() {
    let (send, receive) = mpsc::unbounded_channel();
    let (one, mut first) = mpsc::unbounded_channel();
    let (two, mut second) = mpsc::unbounded_channel();
    let task = tokio::spawn(fan_out(receive, vec![one, two]));
    let change = Change {
        jobs: true,
        printers: false,
    };
    send.send(change).unwrap();
    assert_eq!(next(&mut first, Duration::from_secs(5)).await, Some(change));
    assert_eq!(
        next(&mut second, Duration::from_secs(5)).await,
        Some(change)
    );
    drop(first);
    send.send(change).unwrap();
    assert_eq!(
        next(&mut second, Duration::from_secs(5)).await,
        Some(change)
    );
    drop(second);
    send.send(change).unwrap();
    assert!(timeout(Duration::from_secs(5), task).await.is_ok());
}
