//! The cleanup of a run: what it gives back when something goes wrong, what it cannot give back and
//! says so, and that nothing of anybody else is touched.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use sysdeck_backup_snap::{Copied, CopyFailure, FakeCapture, RunnerError};
use sysdeck_backup_zfs::{Cause, Leftover, Resource};

use common::{good, run_with, zfs};

#[test]
fn each_step_that_fails_stops_the_run_and_gives_back_what_was_reached() {
    let cases = [
        ("create", Cause::Create, 0),
        ("hold", Cause::Hold, 0),
        ("mount", Cause::Mount, 0),
    ];
    for (step, cause, remaining) in cases {
        let mut zfs = zfs();
        zfs.fail(step, RunnerError::Failed);
        let report = run_with(&mut zfs, &mut good());
        assert_eq!(report.outcome, Err(cause), "{step}");
        assert!(report.left.is_empty(), "{step}: {:?}", report.left);
        assert_eq!(zfs.snapshots().len(), remaining, "{step}");
        assert!(zfs.mounts().is_empty());
    }
}

#[test]
fn a_dataset_that_cannot_be_read_is_not_a_change() {
    let mut zfs = zfs();
    zfs.fail("inspect", RunnerError::Failed);
    let report = run_with(&mut zfs, &mut good());
    assert_eq!(report.outcome, Err(Cause::Inspect));
    assert!(zfs.snapshots().is_empty());
}

#[test]
fn each_way_a_copy_can_fail_is_said_and_the_snapshot_is_given_back() {
    for failure in [
        CopyFailure::Failed,
        CopyFailure::Incomplete,
        CopyFailure::Unreadable,
        CopyFailure::Busy,
        CopyFailure::Refused,
        CopyFailure::Stopped,
    ] {
        let (mut zfs, mut capture) = (zfs(), FakeCapture::new(0));
        capture.end = Err(failure);
        let report = run_with(&mut zfs, &mut capture);
        assert_eq!(report.outcome, Err(Cause::Copy(failure)));
        assert!(report.left.is_empty() && zfs.snapshots().is_empty() && zfs.mounts().is_empty());
    }
}

#[test]
fn what_cannot_be_given_back_is_said_and_left_for_the_sweep_and_the_other_steps_still_run() {
    let mut zfs = zfs();
    zfs.fail("unmount", RunnerError::Busy);
    let report = run_with(&mut zfs, &mut good());
    assert!(report.outcome.is_ok(), "the copy was good");
    assert!(!report.clean());
    assert_eq!(
        report.left[0],
        Leftover {
            resource: Resource::Mount,
            why: RunnerError::Busy
        }
    );
    // The snapshot cannot be destroyed while it is mounted: that is said too.
    assert!(
        report
            .left
            .iter()
            .any(|l| l.resource == Resource::Snapshot && l.why == RunnerError::Busy)
    );
    assert_eq!(zfs.snapshots().len(), 1);
    assert!(
        !zfs.is_held(&zfs.snapshots()[0].snapshot),
        "the hold was released anyway"
    );
}

#[test]
fn a_hold_that_cannot_be_released_keeps_the_snapshot_and_says_so() {
    let mut zfs = zfs();
    zfs.fail("release", RunnerError::Failed);
    let report = run_with(&mut zfs, &mut good());
    assert_eq!(report.left[0].resource, Resource::Hold);
    assert!(
        report
            .left
            .iter()
            .any(|l| l.resource == Resource::Snapshot && l.why == RunnerError::Busy)
    );
    assert!(zfs.mounts().is_empty());
}

#[test]
fn what_is_gone_when_it_is_given_back_counts_as_given_back() {
    let mut zfs = zfs();
    zfs.fail("unmount", RunnerError::Gone);
    zfs.fail("release", RunnerError::Gone);
    let report = run_with(&mut zfs, &mut good());
    assert!(
        report.left.iter().all(|l| l.resource == Resource::Snapshot),
        "{:?}",
        report.left
    );
}

#[test]
fn nothing_of_anybody_else_is_touched() {
    let mut zfs = zfs();
    zfs.plant_foreign("tank/home@daily");
    zfs.plant_foreign("tank/home@sysdeck-bak-lookalike");
    let before = zfs.foreign().clone();
    assert!(run_with(&mut zfs, &mut good()).clean());
    assert_eq!(*zfs.foreign(), before);
    assert!(
        zfs.log
            .iter()
            .all(|l| !l.contains("daily") && !l.contains("lookalike")),
        "{:?}",
        zfs.log
    );
}

#[test]
fn a_trial_that_writes_nothing_is_a_trial() {
    let mut zfs = zfs();
    let report = run_with(&mut zfs, &mut FakeCapture::new(0));
    assert_eq!(report.outcome, Ok(Copied::Nothing));
}
