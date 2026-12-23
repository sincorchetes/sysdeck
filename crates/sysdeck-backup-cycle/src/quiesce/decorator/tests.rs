#![allow(clippy::unwrap_used, clippy::panic)]

//! The call that makes a snapshot, with a unit that says what it is told to and a runner that logs
//! what it is asked, in order.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::{Arc, Mutex};

use sysdeck_backup_snap::{
    Config, Cycle, FakeCapture, FakeRunner, FsKind, Inspection, Layer, Limits, LvUuid, LvmName,
    MemoryJournal, Request, SnapshotName, State, Step,
};
use sysdeck_libvirt::{DomainUuid, sample_uuid};

use super::*;
use crate::quiesce::{Hold, Stop};
use sysdeck_backup_guest::{Refusal, Why};

type Log = Arc<Mutex<Vec<String>>>;

fn note(log: &Log, text: &str) {
    log.lock().unwrap().push(text.to_owned());
}

fn events(log: &Log) -> Vec<String> {
    log.lock().unwrap().clone()
}

#[derive(Debug)]
struct FakeHold {
    log: Log,
    thawed: Option<Thawed>,
    done: bool,
}

impl Hold for FakeHold {
    fn thaw(mut self: Box<Self>) -> Thawed {
        note(&self.log, "thaw");
        self.done = true;
        self.thawed.take().unwrap()
    }
}

impl Drop for FakeHold {
    fn drop(&mut self) {
        if !self.done {
            note(&self.log, "closed without a thaw");
        }
    }
}

struct FakeFreezer {
    log: Log,
    answers: VecDeque<Result<Option<(usize, Thawed)>, Stop>>,
}

impl Freezer for FakeFreezer {
    fn freeze(&mut self, run: RunId, source: &Source) -> Result<Froze, Stop> {
        note(&self.log, &format!("freeze {run} {source}"));
        match self.answers.pop_front().unwrap()? {
            None => Ok(Froze::Nothing),
            Some((frozen, thawed)) => Ok(Froze::Ready {
                frozen,
                hold: Box::new(FakeHold {
                    log: self.log.clone(),
                    thawed: Some(thawed),
                    done: false,
                }),
            }),
        }
    }
}

/// A runner that is the fake one and says, in the log, which of the calls were made.
struct Logged {
    inner: FakeRunner,
    log: Log,
    panic_on_create: bool,
}

impl SnapshotRunner for Logged {
    fn inspect(&mut self, origin: &LvRef) -> Result<Inspection, RunnerError> {
        self.inner.inspect(origin)
    }
    fn create(&mut self, plan: &Plan) -> Result<SnapRef, RunnerError> {
        note(&self.log, "create");
        assert!(!self.panic_on_create, "lvcreate went wrong");
        self.inner.create(plan)
    }
    fn activate(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        note(&self.log, "activate");
        self.inner.activate(snap)
    }
    fn mount(&mut self, snap: &SnapRef, at: &Path, options: &str) -> Result<(), RunnerError> {
        note(&self.log, "mount");
        self.inner.mount(snap, at, options)
    }
    fn usage(&mut self, snap: &SnapRef) -> Result<Usage, RunnerError> {
        self.inner.usage(snap)
    }
    fn unmount(&mut self, at: &Path) -> Result<(), RunnerError> {
        note(&self.log, "unmount");
        self.inner.unmount(at)
    }
    fn remove(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        note(&self.log, "remove");
        self.inner.remove(snap)
    }
}

fn name(text: &str) -> LvmName {
    LvmName::new(text).unwrap()
}

fn pin() -> LvRef {
    LvRef {
        vg: name("vg0"),
        lv: name("data"),
        uuid: LvUuid::new(&format!("{:038}", 1)).unwrap(),
    }
}

fn origin() -> Inspection {
    Inspection {
        at: pin(),
        bytes: 40 << 30,
        fs: FsKind::Xfs,
        layer: Layer::Classic,
        vg_free: 100 << 30,
        pool: None,
    }
}

fn plan() -> Plan {
    Plan {
        origin: pin(),
        name: SnapshotName::new(1_800_000_000, RunId::new(0xab)).unwrap(),
        size: Some(1 << 30),
    }
}

fn quiesced(
    answers: Vec<Result<Option<(usize, Thawed)>, Stop>>,
) -> (Quiesced<Logged, FakeFreezer>, Log) {
    let log: Log = Arc::default();
    let runner = Logged {
        inner: FakeRunner::new(origin()),
        log: log.clone(),
        panic_on_create: false,
    };
    let freezer = FakeFreezer {
        log: log.clone(),
        answers: answers.into(),
    };
    let source = Source::Lvm {
        vg: name("vg0"),
        lv: name("data"),
    };
    (
        Quiesced::new(runner, freezer, RunId::new(0xab), source),
        log,
    )
}

const FROZEN: Result<Option<(usize, Thawed)>, Stop> = Ok(Some((2, Thawed::Thawed)));

#[test]
fn the_snapshot_is_made_between_the_freeze_and_the_thaw_and_the_freeze_says_what_it_is_for() {
    let (mut runner, log) = quiesced(vec![FROZEN]);
    assert!(runner.create(&plan()).is_ok());
    assert_eq!(
        events(&log),
        ["freeze 00000000000000ab vg0/data", "create", "thaw"]
    );
    assert!(!runner.spoiled());
}

#[test]
fn nothing_to_freeze_is_a_snapshot_with_no_thaw() {
    let (mut runner, log) = quiesced(vec![Ok(None)]);
    assert!(runner.create(&plan()).is_ok());
    assert_eq!(events(&log), ["freeze 00000000000000ab vg0/data", "create"]);
}

#[test]
fn a_snapshot_that_fails_is_still_thawed_and_says_how_it_failed() {
    for error in [
        RunnerError::Failed,
        RunnerError::TimedOut,
        RunnerError::Busy,
        RunnerError::Gone,
    ] {
        let (mut runner, log) = quiesced(vec![FROZEN]);
        runner.inner.inner.fail(Step::Create, error);
        assert_eq!(runner.create(&plan()).err(), Some(error));
        assert_eq!(
            events(&log),
            ["freeze 00000000000000ab vg0/data", "create", "thaw"]
        );
        assert!(!runner.spoiled(), "there is no snapshot to spoil");
    }
}

#[test]
fn a_snapshot_that_goes_wrong_by_a_panic_closes_the_connection_and_the_unit_thaws() {
    let (mut runner, log) = quiesced(vec![FROZEN]);
    runner.inner.panic_on_create = true;
    let outcome = catch_unwind(AssertUnwindSafe(|| runner.create(&plan())));
    assert!(outcome.is_err());
    assert_eq!(
        events(&log),
        [
            "freeze 00000000000000ab vg0/data",
            "create",
            "closed without a thaw"
        ]
    );
}

#[test]
fn every_answer_that_is_not_ready_or_nothing_leaves_lvm_alone() {
    let stops = [
        Stop::Abort(vec![(
            DomainUuid::parse(&sample_uuid(0)).unwrap(),
            Why::AgentUnavailable,
        )]),
        Stop::Busy,
        Stop::Unavailable,
        Stop::Refused(Refusal::Volume),
        Stop::Unreachable,
        Stop::Garbled,
    ];
    for stop in stops {
        let (mut runner, log) = quiesced(vec![Err(stop.clone())]);
        assert_eq!(
            runner.create(&plan()).err(),
            Some(RunnerError::Failed),
            "{stop:?}"
        );
        assert_eq!(events(&log), ["freeze 00000000000000ab vg0/data"]);
    }
}

#[test]
fn a_thaw_that_came_late_or_not_at_all_spoils_the_snapshot_and_nothing_uses_it() {
    for late in [Thawed::Deadline, Thawed::Lost] {
        let (mut runner, log) = quiesced(vec![Ok(Some((1, late)))]);
        let snap = runner.create(&plan()).unwrap();
        assert!(runner.spoiled(), "{late:?}");
        assert_eq!(runner.activate(&snap), Err(RunnerError::Failed));
        assert_eq!(
            runner.mount(&snap, Path::new("/x"), "ro"),
            Err(RunnerError::Failed)
        );
        assert!(!events(&log).contains(&"activate".to_owned()));
        assert!(!events(&log).contains(&"mount".to_owned()));
        // What takes it away is not stopped.
        assert_eq!(runner.remove(&snap), Ok(()));
        assert_eq!(runner.unmount(Path::new("/x")), Err(RunnerError::Gone));
        assert!(runner.inspect(&pin()).is_ok());
    }
}

#[test]
fn a_machine_that_could_not_be_thawed_does_not_spoil_a_snapshot_that_was_made_in_time() {
    let (mut runner, _log) = quiesced(vec![Ok(Some((1, Thawed::ThawFailed(1))))]);
    let snap = runner.create(&plan()).unwrap();
    assert!(!runner.spoiled());
    assert_eq!(runner.activate(&snap), Ok(()));
}

#[test]
fn the_cleanup_of_the_run_takes_the_spoiled_snapshot_away_and_the_run_fails() {
    let (mut runner, log) = quiesced(vec![Ok(Some((1, Thawed::Deadline)))]);
    let (mut journal, mut capture) = (MemoryJournal::default(), FakeCapture::new(1));
    let config = Config {
        run_dir: "/run/x".into(),
        limits: Limits::default(),
    };
    let report = Cycle {
        config: &config,
        runner: &mut runner,
        journal: &mut journal,
        capture: &mut capture,
    }
    .run(&Request {
        pin: pin(),
        run: RunId::new(0xab),
        now: 1_800_000_000,
    });
    assert_ne!(report.end, State::Done);
    assert!(report.cause.is_some());
    assert!(runner.inner.inner.snapshots().is_empty(), "nothing is left");
    assert!(report.left.is_empty());
    let calls = events(&log);
    assert!(calls.contains(&"remove".to_owned()), "{calls:?}");
    assert!(!calls.contains(&"mount".to_owned()), "{calls:?}");
}
