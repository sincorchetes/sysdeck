#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;

use common::*;
use sysdeck_backup_snap::*;

fn plan(second: u64) -> Plan {
    let name = SnapshotName::new(NOW + second, RunId::new(second)).unwrap();
    Plan {
        origin: pin(),
        name,
        size: Some(2 * GIB),
    }
}

#[test]
fn the_journal_names_what_a_step_will_make_before_it_makes_it() {
    let mut world = World::new(Layer::Classic);
    world.run();
    let [before_snapshot, before_mount] = &world.journal.history[..] else {
        panic!("{:?}", world.journal.history);
    };
    assert_eq!(before_snapshot.mount, None);
    assert_eq!(
        before_mount.mount.as_deref(),
        Some(Path::new("/run/sysdeck-backup/00000000000000ab"))
    );
    assert_eq!(before_mount.snapshot, before_snapshot.snapshot);
    assert_eq!(before_mount.vg.as_str(), "vg0");
}

#[test]
fn each_snapshot_the_fake_makes_has_its_own_uuid() {
    let mut runner = FakeRunner::new(origin(Layer::Classic));
    let first = runner.create(&plan(1)).unwrap();
    let second = runner.create(&plan(2)).unwrap();
    assert_ne!(first.uuid, second.uuid);
    assert_eq!(
        runner.create(&plan(1)),
        Err(RunnerError::Failed),
        "the same name twice"
    );
}

#[test]
fn the_fake_mounts_only_an_activated_snapshot_that_is_the_one_it_made() {
    let mut runner = FakeRunner::new(origin(Layer::Thin));
    let snap = runner.create(&plan(1)).unwrap();
    let at = Path::new("/run/x");
    assert_eq!(
        runner.mount(&snap, at, "ro"),
        Err(RunnerError::Failed),
        "not activated"
    );
    runner.activate(&snap).unwrap();
    let mut other = snap.clone();
    other.uuid = LvUuid::new(&format!("{:038}", 99)).unwrap();
    assert_eq!(
        runner.mount(&other, at, "ro"),
        Err(RunnerError::Failed),
        "another uuid"
    );
    runner.mount(&snap, at, "ro").unwrap();
    assert_eq!(
        runner.mount(&snap, at, "ro"),
        Err(RunnerError::Busy),
        "already mounted"
    );
    assert_eq!(
        runner.remove(&snap),
        Err(RunnerError::Busy),
        "still mounted"
    );
    runner.unmount(at).unwrap();
    assert_eq!(runner.unmount(at), Err(RunnerError::Gone));
    assert_eq!(
        runner.remove(&other),
        Err(RunnerError::Gone),
        "not the one it made"
    );
    runner.remove(&snap).unwrap();
    assert_eq!(runner.remove(&snap), Err(RunnerError::Gone));
}

#[test]
fn the_errors_say_something_and_never_the_output_of_a_program() {
    let all = [
        RunnerError::Failed,
        RunnerError::Gone,
        RunnerError::Busy,
        RunnerError::TimedOut,
    ];
    let texts: Vec<String> = all.iter().map(ToString::to_string).collect();
    assert!(texts.iter().all(|t| !t.is_empty()));
    let mut unique = texts.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), all.len());
    assert_eq!(SnapError::Invalid("a rule").to_string(), "a rule");
}

#[test]
fn a_name_reads_back_as_what_it_was_made_from() {
    assert_eq!(LvmName::new("vg0").unwrap().as_str(), "vg0");
    assert_eq!(LvmName::new("data").unwrap().as_str(), "data");
}
