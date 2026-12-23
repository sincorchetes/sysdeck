#![allow(clippy::unwrap_used, clippy::panic)]

//! `Quiesced` on a Btrfs subvolume, with the real cycle of the layer: where the snapshot is closed to a
//! spoiled one, and that what the cleanup of the cycle gives back is the snapshot and nothing else.

use std::panic::{AssertUnwindSafe, catch_unwind};

use sysdeck_backup_btrfs::{Config, Cycle, FakeBtrfs, Limits, Request, SubvolUuid};
use sysdeck_backup_snap::{FakeCapture, RunId, Source};

use super::*;
use crate::quiesce::fakes::{Answer, FROZEN, FakeFreezer, Log, events, note};
use crate::quiesce::{Stop, Thawed};

const FS: &str = "d850e6f5-459f-44da-b3be-9a0168fd2c10";
const HOME: &str = "1aa71392-2c05-d64a-a03f-37245336b958";
const SOURCE: &str = "freeze 00000000000000ab btrfs:d850e6f5-459f-44da-b3be-9a0168fd2c10/@home";

fn fs() -> FsUuid {
    FsUuid::new(FS).unwrap()
}

fn subvolume() -> SubvolumePath {
    SubvolumePath::new("@home").unwrap()
}

fn plain() -> Inspection {
    Inspection {
        id: 256,
        uuid: SubvolUuid::new(HOME).unwrap(),
        writable: true,
        missing: 0,
        free: 1 << 40,
        unallocated: 1 << 39,
        metadata_free: 1 << 30,
        nested: 0,
        mounted_inside: 0,
    }
}

/// The fake Btrfs, saying in the log which of the calls were made.
struct Logged {
    inner: FakeBtrfs,
    log: Log,
    panic_on_create: bool,
}

impl BtrfsRunner for Logged {
    fn mount_top(&mut self, fs: &FsUuid, at: &Path) -> Result<(), RunnerError> {
        self.inner.mount_top(fs, at)
    }
    fn inspect(
        &mut self,
        top: &Path,
        fs: &FsUuid,
        subvolume: &SubvolumePath,
    ) -> Result<Inspection, RunnerError> {
        self.inner.inspect(top, fs, subvolume)
    }
    fn create(
        &mut self,
        top: &Path,
        fs: &FsUuid,
        subvolume: &SubvolumePath,
        source: &Pin,
        name: &SnapshotName,
    ) -> Result<SnapRef, RunnerError> {
        note(&self.log, "create");
        assert!(!self.panic_on_create, "btrfs snapshot went wrong");
        self.inner.create(top, fs, subvolume, source, name)
    }
    fn mount_snapshot(&mut self, top: &Path, snap: &SnapRef, at: &Path) -> Result<(), RunnerError> {
        note(&self.log, "mount");
        self.inner.mount_snapshot(top, snap, at)
    }
    fn unmount(&mut self, at: &Path) -> Result<(), RunnerError> {
        self.inner.unmount(at)
    }
    fn destroy(&mut self, top: &Path, snap: &SnapRef) -> Result<(), RunnerError> {
        note(&self.log, "destroy");
        self.inner.destroy(top, snap)
    }
    fn ours(&mut self, top: &Path, fs: &FsUuid) -> Result<Vec<SnapRef>, RunnerError> {
        self.inner.ours(top, fs)
    }
    fn mounted(&mut self, run_dir: &Path) -> Result<Vec<Mounted>, RunnerError> {
        self.inner.mounted(run_dir)
    }
}

fn quiesced(answers: Vec<Answer>) -> (Quiesced<Logged, FakeFreezer>, Log) {
    let log: Log = Log::default();
    let runner = Logged {
        inner: FakeBtrfs::new().with_subvolume(&fs(), &subvolume(), plain()),
        log: log.clone(),
        panic_on_create: false,
    };
    let freezer = FakeFreezer {
        log: log.clone(),
        answers: answers.into(),
    };
    let source = Source::Btrfs {
        fs: fs(),
        subvolume: subvolume(),
    };
    (
        Quiesced::new(runner, freezer, RunId::new(0xab), source),
        log,
    )
}

fn run(runner: &mut Quiesced<Logged, FakeFreezer>) -> sysdeck_backup_btrfs::Report {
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
        fs: fs(),
        subvolume: subvolume(),
        pin: SubvolUuid::new(HOME).unwrap(),
        run: RunId::new(0xab),
        now: 1_800_000_000,
    })
}

#[test]
fn the_snapshot_is_made_between_the_freeze_and_the_thaw_and_then_the_cycle_goes_on() {
    let (mut runner, log) = quiesced(vec![FROZEN]);
    let report = run(&mut runner);
    assert!(report.clean(), "{:?}", report.outcome);
    assert_eq!(events(&log), [SOURCE, "create", "thaw", "mount", "destroy"]);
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
        assert!(run(&mut runner).outcome.is_err());
        assert_eq!(events(&log), [SOURCE, "create", "thaw"]);
    }
}

#[test]
fn a_panic_in_the_snapshot_closes_the_connection_and_the_unit_thaws() {
    let (mut runner, log) = quiesced(vec![FROZEN]);
    runner.inner.panic_on_create = true;
    let outcome = catch_unwind(AssertUnwindSafe(|| run(&mut runner)));
    assert!(outcome.is_err());
    assert_eq!(events(&log), [SOURCE, "create", "closed without a thaw"]);
}

#[test]
fn every_answer_that_is_not_ready_or_nothing_leaves_btrfs_alone() {
    for stop in [
        Stop::Busy,
        Stop::Unavailable,
        Stop::Unreachable,
        Stop::Garbled,
    ] {
        let (mut runner, log) = quiesced(vec![Err(stop.clone())]);
        assert!(run(&mut runner).outcome.is_err(), "{stop:?}");
        assert_eq!(events(&log), [SOURCE]);
        assert!(runner.inner.inner.snapshots().is_empty());
    }
}

#[test]
fn a_thaw_that_came_late_or_not_at_all_is_not_mounted_and_the_cycle_destroys_it() {
    for late in [Thawed::Deadline, Thawed::Lost] {
        let (mut runner, log) = quiesced(vec![Ok(Some((1, late)))]);
        let report = run(&mut runner);
        assert!(report.outcome.is_err(), "{late:?}");
        assert!(runner.spoiled());
        assert!(report.left.is_empty(), "{:?}", report.left);
        assert_eq!(
            events(&log),
            [SOURCE, "create", "thaw", "destroy"],
            "no mount of a snapshot that must not be believed"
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

#[test]
fn what_the_cycle_does_not_do_is_what_the_layer_does() {
    // The sweep asks which mounts of runs there are: the decorator is the layer for it.
    let (mut runner, log) = quiesced(vec![]);
    let run_dir = Path::new("/run/x");
    let top = Path::new("/run/x/00000000000000ab-top");
    let at = Path::new("/run/x/00000000000000ab");
    let name = SnapshotName::new(1_800_000_000, RunId::new(0xab)).unwrap();
    let pin = Pin {
        id: 256,
        uuid: SubvolUuid::new(HOME).unwrap(),
    };
    let fake = &mut runner.inner.inner;
    fake.mount_top(&fs(), top).unwrap();
    let snap = fake.create(top, &fs(), &subvolume(), &pin, &name).unwrap();
    fake.mount_snapshot(top, &snap, at).unwrap();
    let seen = runner.mounted(run_dir).unwrap();
    assert_eq!(seen, runner.inner.inner.mounted(run_dir).unwrap());
    assert!(!seen.is_empty(), "{seen:?}");
    assert_eq!(runner.ours(top, &fs()).unwrap(), vec![snap.clone()]);
    assert!(
        events(&log).is_empty(),
        "the freezer was not asked anything"
    );
}
