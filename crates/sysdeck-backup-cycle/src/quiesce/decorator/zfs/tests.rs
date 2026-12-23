#![allow(clippy::unwrap_used, clippy::panic)]

//! `Quiesced` on a ZFS dataset, with the real cycle of the layer: where the snapshot is closed to a
//! spoiled one, and that what the cleanup of the cycle gives back is the snapshot and nothing else.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use sysdeck_backup_snap::{FakeCapture, RunId, Source};
use sysdeck_backup_zfs::{CanMount, Config, Cycle, FakeZfs, Limits, Request};

use super::*;
use crate::quiesce::Stop;
use crate::quiesce::Thawed;
use crate::quiesce::fakes::{Answer, FROZEN, FakeFreezer, Log, events, note};

const GUID: u64 = 4242;

fn dataset() -> ZfsName {
    ZfsName::new("tank/home").unwrap()
}

fn plain() -> Inspection {
    Inspection {
        filesystem: true,
        guid: GUID,
        available: 10 << 30,
        canmount: CanMount::On,
        encrypted: false,
        key_loaded: false,
    }
}

/// The fake ZFS, saying in the log which of the calls were made.
struct Logged {
    inner: FakeZfs,
    log: Log,
    panic_on_create: bool,
}

impl ZfsRunner for Logged {
    fn inspect(&mut self, dataset: &ZfsName) -> Result<Inspection, RunnerError> {
        self.inner.inspect(dataset)
    }
    fn create(&mut self, dataset: &ZfsName, name: &SnapshotName) -> Result<SnapRef, RunnerError> {
        note(&self.log, "create");
        assert!(!self.panic_on_create, "zfs snapshot went wrong");
        self.inner.create(dataset, name)
    }
    fn hold(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        note(&self.log, "hold");
        self.inner.hold(snap)
    }
    fn mount(&mut self, snap: &SnapRef, at: &Path) -> Result<(), RunnerError> {
        note(&self.log, "mount");
        self.inner.mount(snap, at)
    }
    fn unmount(&mut self, at: &Path) -> Result<(), RunnerError> {
        self.inner.unmount(at)
    }
    fn release(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        note(&self.log, "release");
        self.inner.release(snap)
    }
    fn destroy(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        note(&self.log, "destroy");
        self.inner.destroy(snap)
    }
    fn ours(&mut self, dataset: &ZfsName) -> Result<Vec<SnapRef>, RunnerError> {
        self.inner.ours(dataset)
    }
}

fn quiesced(answers: Vec<Answer>) -> (Quiesced<Logged, FakeFreezer>, Log) {
    let log: Log = Log::default();
    let runner = Logged {
        inner: FakeZfs::new().with_dataset(&dataset(), plain()),
        log: log.clone(),
        panic_on_create: false,
    };
    let freezer = FakeFreezer {
        log: log.clone(),
        answers: answers.into(),
    };
    let source = Source::Zfs(dataset());
    (
        Quiesced::new(runner, freezer, RunId::new(0xab), source),
        log,
    )
}

fn run(runner: &mut Quiesced<Logged, FakeFreezer>) -> sysdeck_backup_zfs::Report {
    let config = Config {
        run_dir: "/run/x".into(),
        limits: Limits::default(),
    };
    let mut capture = FakeCapture::new(0);
    Cycle {
        config: &config,
        runner,
        capture: &mut capture,
    }
    .run(&Request {
        dataset: dataset(),
        pin: GUID,
        run: RunId::new(0xab),
        now: 1_800_000_000,
    })
}

#[test]
fn the_snapshot_is_made_between_the_freeze_and_the_thaw_and_then_the_cycle_goes_on() {
    let (mut runner, log) = quiesced(vec![FROZEN]);
    let report = run(&mut runner);
    assert!(report.clean(), "{:?}", report.outcome);
    assert_eq!(
        events(&log),
        [
            "freeze 00000000000000ab zfs:tank/home",
            "create",
            "thaw",
            "hold",
            "mount",
            "release",
            "destroy"
        ]
    );
    assert!(runner.inner.inner.snapshots().is_empty());
}

#[test]
fn nothing_to_freeze_is_a_snapshot_with_no_thaw() {
    let (mut runner, log) = quiesced(vec![Ok(None)]);
    assert!(run(&mut runner).clean());
    assert!(!events(&log).contains(&"thaw".to_owned()));
}

#[test]
fn a_snapshot_that_fails_is_still_thawed() {
    for error in [RunnerError::Failed, RunnerError::TimedOut] {
        let (mut runner, log) = quiesced(vec![FROZEN]);
        runner.inner.inner.fail("create", error);
        let report = run(&mut runner);
        assert!(report.outcome.is_err());
        assert_eq!(
            events(&log),
            ["freeze 00000000000000ab zfs:tank/home", "create", "thaw"]
        );
    }
}

#[test]
fn a_panic_in_the_snapshot_closes_the_connection_and_the_unit_thaws() {
    let (mut runner, log) = quiesced(vec![FROZEN]);
    runner.inner.panic_on_create = true;
    let outcome = catch_unwind(AssertUnwindSafe(|| run(&mut runner)));
    assert!(outcome.is_err());
    assert_eq!(
        events(&log),
        [
            "freeze 00000000000000ab zfs:tank/home",
            "create",
            "closed without a thaw"
        ]
    );
}

#[test]
fn every_answer_that_is_not_ready_or_nothing_leaves_zfs_alone() {
    for stop in [
        Stop::Busy,
        Stop::Unavailable,
        Stop::Unreachable,
        Stop::Garbled,
    ] {
        let (mut runner, log) = quiesced(vec![Err(stop.clone())]);
        assert!(run(&mut runner).outcome.is_err(), "{stop:?}");
        assert_eq!(events(&log), ["freeze 00000000000000ab zfs:tank/home"]);
        assert!(runner.inner.inner.snapshots().is_empty());
    }
}

#[test]
fn a_thaw_that_came_late_or_not_at_all_is_not_held_or_mounted_and_the_cycle_destroys_it() {
    for late in [Thawed::Deadline, Thawed::Lost] {
        let (mut runner, log) = quiesced(vec![Ok(Some((1, late)))]);
        let report = run(&mut runner);
        assert!(report.outcome.is_err(), "{late:?}");
        assert!(runner.spoiled());
        assert!(report.left.is_empty(), "{:?}", report.left);
        assert_eq!(
            events(&log),
            [
                "freeze 00000000000000ab zfs:tank/home",
                "create",
                "thaw",
                "destroy"
            ],
            "no hold, no mount and no release of a hold that was never taken"
        );
        assert!(runner.inner.inner.snapshots().is_empty());
        assert!(runner.inner.inner.mounts().is_empty());
    }
}

#[test]
fn a_machine_that_could_not_be_thawed_does_not_spoil_a_snapshot_made_in_time() {
    let (mut runner, _log) = quiesced(vec![Ok(Some((1, Thawed::ThawFailed(1))))]);
    assert!(run(&mut runner).clean());
    assert!(!runner.spoiled());
}
