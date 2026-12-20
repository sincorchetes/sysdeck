//! The table of jobs: the moves between states, who may look and stop, that a job ends once, and that
//! what is kept is bounded.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashMap;
use std::thread;
use std::time::Duration;

use sysdeck_backup_wire::Progress;
use sysdeck_backupd::jobs::{Jobs, State, Stopping};

const ME: u32 = 1000;

fn counts() -> (HashMap<String, u64>, String) {
    (
        HashMap::from([("files".to_owned(), 3), ("bytes".to_owned(), 9)]),
        "/x/1000/0000000000000001".to_owned(),
    )
}

#[test]
fn a_job_begins_going_and_is_seen_only_by_its_person() {
    let jobs = Jobs::default();
    jobs.begin(1, ME);
    let view = jobs.view(1, ME).unwrap();
    assert_eq!(
        (view.state, view.progress),
        (State::Running, Progress::default())
    );
    assert!(
        jobs.view(1, ME + 1).is_none(),
        "somebody else's is not there"
    );
    assert!(jobs.view(2, ME).is_none());
}

#[test]
fn what_is_written_so_far_is_kept_until_the_end_and_not_after() {
    let jobs = Jobs::default();
    jobs.begin(1, ME);
    jobs.progress(
        1,
        Progress {
            files: 2,
            bytes: 20,
        },
    );
    assert_eq!(jobs.view(1, ME).unwrap().progress.files, 2);
    jobs.end(1, Ok(counts()));
    jobs.progress(
        1,
        Progress {
            files: 9,
            bytes: 90,
        },
    );
    assert_eq!(
        jobs.view(1, ME).unwrap().progress.files,
        2,
        "a late word changes nothing"
    );
    jobs.progress(7, Progress { files: 1, bytes: 1 });
    assert_eq!(
        jobs.len(),
        1,
        "a word about a job that is not there makes none"
    );
}

#[test]
fn it_ends_once_whatever_comes_later() {
    let jobs = Jobs::default();
    jobs.begin(1, ME);
    let first = jobs.end(1, Ok(counts()));
    assert!(matches!(first, Some(State::Done { .. })));
    assert_eq!(
        jobs.end(1, Err("failed")),
        None,
        "the second end is nothing"
    );
    assert_eq!(jobs.stop(1, ME), Stopping::Already);
    assert!(matches!(
        jobs.view(1, ME).unwrap().state,
        State::Done { .. }
    ));
    assert_eq!(
        jobs.end(99, Ok(counts())),
        None,
        "nor does an unknown one end"
    );
}

#[test]
fn a_stop_is_one_move_and_a_second_does_nothing() {
    let jobs = Jobs::default();
    let cancel = jobs.begin(1, ME);
    assert_eq!(jobs.stop(1, ME + 1), Stopping::Unknown);
    assert_eq!(jobs.stop(2, ME), Stopping::Unknown);
    assert_eq!(jobs.stop(1, ME), Stopping::Started);
    assert_eq!(jobs.view(1, ME).unwrap().state, State::Cancelling);
    assert_eq!(jobs.stop(1, ME), Stopping::Already);
    let waiter = thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(async {
                tokio::time::timeout(Duration::from_secs(2), cancel.notified())
                    .await
                    .is_ok()
            })
    });
    assert!(
        waiter.join().unwrap(),
        "the class is told, and once is enough to be heard"
    );
}

#[test]
fn what_is_gone_after_a_stop_is_cancelled_and_what_was_whole_is_whole() {
    let jobs = Jobs::default();
    jobs.begin(1, ME);
    jobs.stop(1, ME);
    assert_eq!(jobs.end(1, Err("unavailable")), Some(State::Cancelled));
    assert_eq!(jobs.view(1, ME).unwrap().state, State::Cancelled);
    jobs.begin(2, ME);
    jobs.stop(2, ME);
    assert!(matches!(
        jobs.end(2, Ok(counts())),
        Some(State::Done { .. })
    ));
    jobs.begin(4, ME);
    jobs.stop(4, ME);
    assert_eq!(
        jobs.end(4, Err("failed")),
        Some(State::Failed("failed")),
        "the class did not confirm that it was gone: that is not a cancel"
    );
    jobs.begin(3, ME);
    assert_eq!(
        jobs.end(3, Err("busy")),
        Some(State::Failed("busy")),
        "not stopped is a failure"
    );
}

#[test]
fn a_stop_that_comes_after_the_end_does_not_move_the_state() {
    let jobs = Jobs::default();
    jobs.begin(1, ME);
    jobs.end(1, Err("failed"));
    assert_eq!(jobs.stop(1, ME), Stopping::Already);
    assert_eq!(jobs.view(1, ME).unwrap().state, State::Failed("failed"));
}

#[test]
fn every_state_has_its_word() {
    assert_eq!(State::Running.word(), "running");
    assert_eq!(State::Cancelling.word(), "cancelling");
    assert_eq!(State::Failed("x").word(), "failed");
    assert_eq!(State::Cancelled.word(), "cancelled");
    let (counts, folder) = counts();
    assert_eq!(State::Done { counts, folder }.word(), "done");
}

#[test]
fn only_a_few_that_have_ended_are_kept_and_the_oldest_go_first() {
    let jobs = Jobs::keeping(2, Duration::from_secs(3600));
    for run in 1..=4 {
        jobs.begin(run, ME);
        jobs.end(run, Ok(counts()));
        thread::sleep(Duration::from_millis(5));
    }
    jobs.begin(5, ME);
    assert!(
        jobs.view(1, ME).is_none() && jobs.view(2, ME).is_none(),
        "the oldest are gone"
    );
    assert!(jobs.view(3, ME).is_some() && jobs.view(4, ME).is_some());
    assert_eq!(
        jobs.view(5, ME).unwrap().state,
        State::Running,
        "one that goes is never taken out"
    );
    assert_eq!(jobs.len(), 3);
}

#[test]
fn what_is_kept_too_long_is_taken_out_without_anybody_asking_for_it() {
    let jobs = Jobs::keeping(8, Duration::from_millis(40));
    jobs.begin(1, ME);
    jobs.end(1, Ok(counts()));
    jobs.begin(2, ME);
    thread::sleep(Duration::from_millis(80));
    jobs.begin(3, ME);
    assert!(jobs.view(1, ME).is_none(), "after its time");
    assert_eq!(
        jobs.view(2, ME).unwrap().state,
        State::Running,
        "a job that goes does not expire"
    );
    assert_eq!(jobs.len(), 2);
}

#[test]
fn the_default_table_keeps_eight_for_fifteen_minutes() {
    assert_eq!(sysdeck_backupd::jobs::KEPT_ENDED, 8);
    assert_eq!(sysdeck_backupd::jobs::KEPT_FOR, Duration::from_secs(900));
}

#[test]
fn the_table_says_whether_it_holds_anything() {
    let jobs = Jobs::default();
    assert!(jobs.is_empty());
    assert_eq!(jobs.len(), 0);
    jobs.begin(1, ME);
    assert!(!jobs.is_empty() && jobs.len() == 1);
}
