#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use sysdeck_backup_schedule::{Cycles, Destination, Ran, Summary, pass};
use sysdeck_backup_snap::{CopyFailure, LvmName, Source, VolumeList};
use sysdeck_backup_state::{Outcome, Profile, VolumeState, read, record};
use sysdeck_backup_wire::Reach;
use sysdeck_testutil::TempDir;

const HOUR: u64 = 3600;
const T0: u64 = 1_800_000_000;

type Log = Rc<RefCell<Vec<String>>>;

struct Disk {
    reach: Result<Reach, CopyFailure>,
    log: Log,
}

impl Destination for Disk {
    fn reach(&mut self) -> Result<Reach, CopyFailure> {
        self.log.borrow_mut().push("probe".into());
        self.reach
    }
}

struct Runs {
    ends: Vec<Ran>,
    log: Log,
}

impl Cycles for Runs {
    fn run(&mut self, source: &Source) -> Ran {
        self.log.borrow_mut().push(format!("run {source}"));
        self.ends.remove(0)
    }
}

fn name(text: &str) -> LvmName {
    LvmName::new(text).unwrap()
}

/// One pass at `at` over `vg0/a` and `vg0/b`; the clock moves a second at each reading.
fn go(
    dir: &Path,
    at: u64,
    reach: Result<Reach, CopyFailure>,
    ends: Vec<Ran>,
) -> (Summary, Vec<String>) {
    go_over("vg0/a /a\nvg0/b /b\n", dir, at, reach, ends)
}

fn go_over(
    list: &str,
    dir: &Path,
    at: u64,
    reach: Result<Reach, CopyFailure>,
    ends: Vec<Ran>,
) -> (Summary, Vec<String>) {
    let log = Log::default();
    let (mut disk, mut runs) = (
        Disk {
            reach,
            log: log.clone(),
        },
        Runs {
            ends,
            log: log.clone(),
        },
    );
    let mut clock = at;
    let mut now = || {
        clock += 1;
        clock
    };
    let volumes = VolumeList::parse_all(list).unwrap();
    let summary = pass(
        &volumes,
        &Profile::default(),
        dir,
        &mut now,
        &mut disk,
        &mut runs,
    );
    let seen = log.borrow().clone();
    (summary, seen)
}

fn state(dir: &Path, lv: &str) -> Option<VolumeState> {
    read(dir, &name("vg0"), &name(lv)).unwrap()
}

fn last(dir: &Path, lv: &str) -> Option<Outcome> {
    state(dir, lv).and_then(|s| s.last).map(|(_, o)| o)
}

fn counts(s: Summary) -> [u32; 5] {
    [s.not_due, s.done, s.offline, s.busy, s.failed]
}

#[test]
fn volumes_are_asked_one_at_a_time_and_the_destination_before_each_run() {
    let dir = TempDir::new("pass-serial");
    let (summary, seen) = go(
        dir.path(),
        T0,
        Ok(Reach::Reachable),
        vec![Ran::Done, Ran::Done],
    );
    assert_eq!(seen, ["probe", "run vg0/a", "probe", "run vg0/b"]);
    assert_eq!(counts(summary), [0, 2, 0, 0, 0]);
    assert!(summary.is_clean());
    assert_eq!(state(dir.path(), "a"), None, "a run writes its own record");
}

#[test]
fn what_is_not_due_asks_nobody_anything() {
    let dir = TempDir::new("pass-notdue");
    for lv in ["a", "b"] {
        record(dir.path(), &name("vg0"), &name(lv), T0, Outcome::Done).unwrap();
    }
    let (summary, seen) = go(dir.path(), T0 + 2 * HOUR, Ok(Reach::Reachable), vec![]);
    assert!(seen.is_empty(), "{seen:?}");
    assert_eq!(counts(summary), [2, 0, 0, 0, 0]);
    let (summary, seen) = go(
        dir.path(),
        T0 + 24 * HOUR,
        Ok(Reach::Reachable),
        vec![Ran::Done, Ran::Done],
    );
    assert_eq!(
        (counts(summary), seen.len()),
        ([0, 2, 0, 0, 0], 4),
        "due at the interval"
    );
}

#[test]
fn a_disk_that_is_away_is_noted_and_skipped_and_is_asked_again_at_the_next_pass() {
    let dir = TempDir::new("pass-offline");
    let (summary, seen) = go(dir.path(), T0, Ok(Reach::Offline), vec![]);
    assert_eq!(
        seen,
        ["probe", "probe"],
        "no run, and a question for each volume"
    );
    assert_eq!(counts(summary), [0, 0, 2, 0, 0]);
    assert!(summary.is_clean(), "away is not a failure");
    assert_eq!(last(dir.path(), "a"), Some(Outcome::Offline));
    assert_eq!(state(dir.path(), "a").unwrap().failed, None);
    let (summary, _) = go(dir.path(), T0 + HOUR, Ok(Reach::Offline), vec![]);
    assert_eq!(
        counts(summary),
        [0, 0, 2, 0, 0],
        "a skip holds nothing back"
    );
    let (summary, _) = go(
        dir.path(),
        T0 + 2 * HOUR,
        Ok(Reach::Reachable),
        vec![Ran::Done, Ran::Done],
    );
    assert_eq!(counts(summary), [0, 2, 0, 0, 0], "and the disk came back");
}

#[test]
fn another_repository_and_a_class_that_cannot_tell_are_failures_that_hold_the_retry_back() {
    for reach in [Ok(Reach::Wrong), Err(CopyFailure::Failed)] {
        let dir = TempDir::new("pass-wrong");
        let (summary, seen) = go(dir.path(), T0, reach, vec![]);
        assert_eq!(seen, ["probe", "probe"]);
        assert_eq!(counts(summary), [0, 0, 0, 0, 2]);
        assert!(!summary.is_clean());
        let expected = if reach == Ok(Reach::Wrong) {
            Outcome::Wrong
        } else {
            Outcome::Failed
        };
        assert_eq!(last(dir.path(), "b"), Some(expected), "{reach:?}");
        let (summary, seen) = go(dir.path(), T0 + HOUR, reach, vec![]);
        assert_eq!(
            (counts(summary), seen.len()),
            ([2, 0, 0, 0, 0], 0),
            "held for 6 hours"
        );
        let (summary, _) = go(dir.path(), T0 + 6 * HOUR + 10, reach, vec![]);
        assert_eq!(counts(summary), [0, 0, 0, 0, 2], "and tried again after");
    }
}

#[test]
fn each_end_of_a_run_is_counted_and_recorded_by_whoever_knows_it() {
    let dir = TempDir::new("pass-ends");
    let (summary, _) = go(
        dir.path(),
        T0,
        Ok(Reach::Reachable),
        vec![Ran::Failed, Ran::Lost],
    );
    assert_eq!(counts(summary), [0, 0, 0, 0, 2]);
    assert_eq!(
        state(dir.path(), "a"),
        None,
        "the run that failed wrote its own"
    );
    assert_eq!(
        last(dir.path(), "b"),
        Some(Outcome::Failed),
        "the run that was lost did not"
    );
    let other = TempDir::new("pass-ends-2");
    let (summary, _) = go(
        other.path(),
        T0,
        Ok(Reach::Reachable),
        vec![Ran::Busy, Ran::NotBegun],
    );
    assert_eq!(counts(summary), [0, 0, 0, 1, 1]);
    assert_eq!(last(other.path(), "a"), Some(Outcome::Busy));
    assert_eq!(
        state(other.path(), "a").unwrap().failed,
        None,
        "busy is not a failure"
    );
    assert_eq!(last(other.path(), "b"), Some(Outcome::Failed));
}

#[test]
fn a_record_that_is_damaged_is_replaced_and_does_not_stop_the_pass() {
    let dir = TempDir::new("pass-damaged");
    std::fs::write(dir.path().join("vg0~a"), "not a record").unwrap();
    let (summary, _) = go(dir.path(), T0, Ok(Reach::Offline), vec![]);
    assert_eq!(counts(summary), [0, 0, 2, 0, 0]);
    assert_eq!(last(dir.path(), "a"), Some(Outcome::Offline));
}

#[test]
fn the_time_of_a_record_is_the_time_it_is_written_and_not_that_of_the_start() {
    let dir = TempDir::new("pass-clock");
    go(dir.path(), T0, Ok(Reach::Offline), vec![]);
    let (a, b) = (
        state(dir.path(), "a").unwrap(),
        state(dir.path(), "b").unwrap(),
    );
    assert!(a.last.unwrap().0 > T0 && b.last.unwrap().0 > a.last.unwrap().0);
}

#[test]
fn a_dataset_is_one_more_source_in_the_pass_with_its_own_record_and_its_own_calendar() {
    let dir = TempDir::new("pass-zfs");
    let list = "vg0/a /a\nzfs:tank/home /home\n";
    let (summary, seen) = go_over(
        list,
        dir.path(),
        T0,
        Ok(Reach::Reachable),
        vec![Ran::Done, Ran::Lost],
    );
    assert_eq!(
        seen,
        ["probe", "run vg0/a", "probe", "run zfs:tank/home"],
        "one at a time, in the order of the list"
    );
    assert_eq!(counts(summary), [0, 1, 0, 0, 1]);
    let dataset = Source::parse("zfs:tank/home").unwrap();
    let record = sysdeck_backup_state::read_of(dir.path(), &dataset)
        .unwrap()
        .unwrap();
    assert_eq!(record.last.map(|(_, o)| o), Some(Outcome::Failed));
    assert_eq!(state(dir.path(), "a"), None);
    // A failure is tried again after the retry time and not before: the record of the dataset is
    // what says so, as the record of a volume does.
    let (summary, seen) = go_over(
        list,
        dir.path(),
        T0 + 2 * HOUR,
        Ok(Reach::Reachable),
        vec![Ran::Done],
    );
    assert_eq!(seen, ["probe", "run vg0/a"]);
    assert_eq!(counts(summary), [1, 1, 0, 0, 0]);
}

#[test]
fn a_subvolume_is_one_more_source_with_a_record_under_its_own_file() {
    let dir = TempDir::new("pass-btrfs");
    let source = "btrfs:d850e6f5-459f-44da-b3be-9a0168fd2c10/@home";
    let list = format!("vg0/a /a\n{source} /home\n");
    let reach = Ok(Reach::Reachable);
    let (summary, seen) = go_over(&list, dir.path(), T0, reach, vec![Ran::Done, Ran::Lost]);
    assert_eq!(seen[3], format!("run {source}"));
    assert_eq!(counts(summary), [0, 1, 0, 0, 1]);
    let found = sysdeck_backup_state::read_of(dir.path(), &Source::parse(source).unwrap());
    assert_eq!(found.unwrap().unwrap().last.unwrap().1, Outcome::Failed);
}
