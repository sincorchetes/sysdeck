//! The fakes that the tests of everything above stand on: they have to do what they say.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_snap::{RunId, SnapshotName, ZfsName};
use sysdeck_backup_zfs::{
    Call, CanMount, Exec, ExecError, FakeExec, FakeZfs, Inspection, Output, Snapshot, ZfsRunner,
};

fn dataset() -> ZfsName {
    ZfsName::new("tank/home").unwrap()
}

fn plain(guid: u64) -> Inspection {
    Inspection {
        filesystem: true,
        guid,
        available: 1 << 40,
        canmount: CanMount::On,
        encrypted: false,
        key_loaded: false,
    }
}

fn name(run: u64) -> SnapshotName {
    SnapshotName::new(1_800_000_000, RunId::new(run)).unwrap()
}

#[test]
fn the_command_layer_answers_in_order_and_says_what_it_was_not_told_about() {
    let one = Call::inspect(&dataset());
    let two = Call::ours(&dataset());
    let mut exec = FakeExec::new()
        .expect(one.clone(), Ok(Output::ok("a")))
        .expect(two.clone(), Err(ExecError::TimedOut));
    assert_eq!(exec.left(), 2);
    assert_eq!(exec.run(&two), Err(ExecError::Spawn), "not the next one");
    assert_eq!(exec.unexpected, std::slice::from_ref(&two));
    assert_eq!(exec.left(), 2, "and nothing was used up by it");
    assert_eq!(exec.run(&one), Ok(Output::ok("a")));
    assert_eq!(exec.left(), 1);
    assert_eq!(exec.run(&two), Err(ExecError::TimedOut));
    assert_eq!(exec.left(), 0);
    assert_eq!(
        exec.run(&two),
        Err(ExecError::Spawn),
        "nothing is left to answer"
    );
    assert_eq!(exec.seen, [two.clone(), one, two.clone(), two]);
}

#[test]
fn an_output_that_ended_well_and_one_that_did_not() {
    assert!(Output::ok("x").success && Output::ok("x").stdout == "x");
    assert!(!Output::failed().success && Output::failed().stdout.is_empty());
}

#[test]
fn each_snapshot_that_is_made_has_a_guid_of_its_own() {
    let mut zfs = FakeZfs::new().with_dataset(&dataset(), plain(1));
    let first = zfs.create(&dataset(), &name(1)).unwrap();
    let second = zfs.create(&dataset(), &name(2)).unwrap();
    assert_ne!(first.guid, second.guid);
    assert!(first.guid > 0 && second.guid > first.guid);
    assert_eq!(zfs.snapshots().len(), 2);
}

#[test]
fn a_hold_is_there_until_it_is_released() {
    let mut zfs = FakeZfs::new().with_dataset(&dataset(), plain(1));
    let snap = zfs.create(&dataset(), &name(1)).unwrap();
    assert!(!zfs.is_held(&snap.snapshot));
    zfs.hold(&snap).unwrap();
    assert!(zfs.is_held(&snap.snapshot));
    zfs.release(&snap).unwrap();
    assert!(!zfs.is_held(&snap.snapshot));
}

#[test]
fn the_snapshots_of_others_are_remembered_so_that_a_test_can_see_they_are_still_there() {
    let mut zfs = FakeZfs::new();
    assert!(zfs.foreign().is_empty());
    zfs.plant_foreign("tank/home@daily");
    zfs.plant_foreign("tank/data@weekly");
    assert_eq!(zfs.foreign().len(), 2);
    assert!(zfs.foreign().contains("tank/home@daily"));
}

#[test]
fn a_dataset_that_is_made_again_changes_when_the_step_is_made_that_time_and_not_before() {
    let mut zfs = FakeZfs::new().with_dataset(&dataset(), plain(1));
    zfs.swap_at("inspect", 3, &dataset(), 99);
    let guids: Vec<u64> = (0..4)
        .map(|_| zfs.inspect(&dataset()).unwrap().guid)
        .collect();
    assert_eq!(guids, [1, 1, 99, 99]);
    let mut other = FakeZfs::new().with_dataset(&dataset(), plain(1));
    other.swap_at("ours", 1, &dataset(), 99);
    assert_eq!(
        other.inspect(&dataset()).unwrap().guid,
        1,
        "another step does not change it"
    );
}

#[test]
fn a_step_fails_while_it_is_told_to_and_works_again_when_it_is_healed() {
    let mut zfs = FakeZfs::new().with_dataset(&dataset(), plain(1));
    zfs.fail("inspect", sysdeck_backup_snap::RunnerError::Busy);
    assert_eq!(
        zfs.inspect(&dataset()),
        Err(sysdeck_backup_snap::RunnerError::Busy)
    );
    assert_eq!(
        zfs.create(&dataset(), &name(1)).map(|_| ()),
        Ok(()),
        "the others work"
    );
    zfs.heal("inspect");
    assert!(zfs.inspect(&dataset()).is_ok());
}

#[test]
fn a_snapshot_is_destroyed_by_name_and_guid_and_not_while_it_is_held_or_mounted() {
    let mut zfs = FakeZfs::new().with_dataset(&dataset(), plain(1));
    let snap = zfs.create(&dataset(), &name(1)).unwrap();
    let wrong = sysdeck_backup_zfs::SnapRef {
        guid: snap.guid + 1,
        ..snap.clone()
    };
    assert_eq!(
        zfs.destroy(&wrong),
        Err(sysdeck_backup_snap::RunnerError::Failed)
    );
    zfs.hold(&snap).unwrap();
    assert_eq!(
        zfs.destroy(&snap),
        Err(sysdeck_backup_snap::RunnerError::Busy)
    );
    zfs.release(&snap).unwrap();
    zfs.mount(&snap, std::path::Path::new("/run/x")).unwrap();
    assert_eq!(
        zfs.destroy(&snap),
        Err(sysdeck_backup_snap::RunnerError::Busy)
    );
    zfs.unmount(std::path::Path::new("/run/x")).unwrap();
    assert_eq!(zfs.destroy(&snap), Ok(()));
    assert_eq!(
        zfs.destroy(&snap),
        Err(sysdeck_backup_snap::RunnerError::Gone)
    );
    let _ = Snapshot::new(dataset(), name(1));
}
