//! The fake behaves as a Btrfs does where the run and the sweep depend on it, or what they prove
//! with it would be nothing.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::{Path, PathBuf};

use common::*;
use sysdeck_backup_btrfs::{BtrfsRunner, Change, FakeBtrfs};
use sysdeck_backup_snap::{FsUuid, RunnerError};

fn mounted() -> FakeBtrfs {
    let mut btrfs = btrfs();
    btrfs.mount_top(&fs(), &top()).unwrap();
    btrfs
}

#[test]
fn the_top_level_is_mounted_once_and_only_of_a_file_system_that_is_there() {
    let mut btrfs = btrfs();
    assert_eq!(btrfs.mount_top(&fs(), &top()), Ok(()));
    assert_eq!(btrfs.mount_top(&fs(), &top()), Err(RunnerError::Busy));
    let other = FsUuid::new("11111111-2222-3333-4444-555555555555").unwrap();
    assert_eq!(
        btrfs.mount_top(&other, Path::new("/x")),
        Err(RunnerError::Failed)
    );
    assert_eq!(btrfs.unmount(&top()), Ok(()));
    assert_eq!(btrfs.unmount(&top()), Err(RunnerError::Gone));
}

#[test]
fn a_subvolume_is_read_through_a_top_level_that_is_mounted_and_is_gone_if_it_is_not_there() {
    let mut btrfs = btrfs();
    assert_eq!(
        btrfs.inspect(&top(), &fs(), &path("@home")),
        Err(RunnerError::Failed),
        "no top level"
    );
    btrfs.mount_top(&fs(), &top()).unwrap();
    assert_eq!(btrfs.inspect(&top(), &fs(), &path("@home")), Ok(plain()));
    assert_eq!(
        btrfs.inspect(&top(), &fs(), &path("other")),
        Err(RunnerError::Gone)
    );
    assert_eq!(btrfs.subvolume(&fs(), &path("@home")), Some(&plain()));
    assert_eq!(btrfs.subvolume(&fs(), &path("other")), None);
}

#[test]
fn a_snapshot_has_the_parent_that_the_subvolume_has_and_a_name_is_made_once() {
    let mut btrfs = mounted();
    let made = btrfs
        .create(&top(), &fs(), &path("@home"), &plain().pin(), &name())
        .unwrap();
    assert_eq!(
        (&made.parent, &made.name, &made.fs),
        (&uuid(HOME), &name(), &fs())
    );
    assert_ne!(made.uuid, uuid(HOME));
    assert_eq!(
        btrfs.create(&top(), &fs(), &path("@home"), &plain().pin(), &name()),
        Err(RunnerError::Busy)
    );
    let second =
        sysdeck_backup_snap::SnapshotName::new(NOW + 1, sysdeck_backup_snap::RunId::new(2))
            .unwrap();
    let again = btrfs
        .create(&top(), &fs(), &path("@home"), &plain().pin(), &second)
        .unwrap();
    assert_ne!((again.id, &again.uuid), (made.id, &made.uuid));
}

#[test]
fn a_snapshot_is_made_of_the_subvolume_that_was_seen_and_no_other() {
    let mut btrfs = mounted();
    let mut stale = plain();
    stale.uuid = uuid(NESTED);
    assert_eq!(
        btrfs.create(&top(), &fs(), &path("@home"), &stale.pin(), &name()),
        Err(RunnerError::Failed)
    );
    assert_eq!(
        btrfs.create(&top(), &fs(), &path("nope"), &plain().pin(), &name()),
        Err(RunnerError::Failed)
    );
    let other = FsUuid::new("11111111-2222-3333-4444-555555555555").unwrap();
    assert_eq!(
        btrfs.create(&top(), &other, &path("@home"), &plain().pin(), &name()),
        Err(RunnerError::Failed)
    );
    assert_eq!(
        btrfs.create(
            Path::new("/not/mounted"),
            &fs(),
            &path("@home"),
            &plain().pin(),
            &name()
        ),
        Err(RunnerError::Failed)
    );
    assert!(btrfs.snapshots().is_empty());
}

#[test]
fn a_snapshot_is_destroyed_by_its_identity_and_not_while_it_is_mounted() {
    let mut btrfs = mounted();
    let made = btrfs
        .create(&top(), &fs(), &path("@home"), &plain().pin(), &name())
        .unwrap();
    let at = PathBuf::from(format!("{RUN_DIR}/00000000000000ab"));
    btrfs.mount_snapshot(&top(), &made, &at).unwrap();
    assert!(btrfs.mounts().contains(&&at));
    assert_eq!(btrfs.destroy(&top(), &made), Err(RunnerError::Busy));
    let mut other = made.clone();
    other.id += 1;
    assert_eq!(btrfs.destroy(&top(), &other), Err(RunnerError::Failed));
    let mut elsewhere = made.clone();
    elsewhere.name =
        sysdeck_backup_snap::SnapshotName::new(NOW, sysdeck_backup_snap::RunId::new(9)).unwrap();
    assert_eq!(btrfs.destroy(&top(), &elsewhere), Err(RunnerError::Gone));
    assert_eq!(
        btrfs.destroy(Path::new("/not/mounted"), &made),
        Err(RunnerError::Failed)
    );
    btrfs.unmount(&at).unwrap();
    assert_eq!(
        btrfs.ours(&top(), &fs()).unwrap(),
        std::slice::from_ref(&made)
    );
    assert_eq!(btrfs.destroy(&top(), &made), Ok(()));
    assert_eq!(btrfs.destroy(&top(), &made), Err(RunnerError::Gone));
    assert!(btrfs.ours(&top(), &fs()).unwrap().is_empty());
}

#[test]
fn only_a_snapshot_that_is_there_is_mounted_and_only_through_a_top_level() {
    let mut btrfs = mounted();
    let ghost = snap_ref(7, 500);
    let at = PathBuf::from(format!("{RUN_DIR}/0000000000000007"));
    assert_eq!(
        btrfs.mount_snapshot(&top(), &ghost, &at),
        Err(RunnerError::Failed)
    );
    let made = btrfs
        .create(&top(), &fs(), &path("@home"), &plain().pin(), &name())
        .unwrap();
    assert_eq!(
        btrfs.mount_snapshot(Path::new("/x"), &made, &at),
        Err(RunnerError::Failed)
    );
    assert!(!btrfs.mounts().contains(&&at));
}

#[test]
fn the_ours_of_a_file_system_are_the_ones_of_that_file_system() {
    let mut btrfs = mounted();
    let other = FsUuid::new("11111111-2222-3333-4444-555555555555").unwrap();
    let mut planted = snap_ref(5, 300);
    planted.fs = other.clone();
    btrfs.plant(&planted, None, None);
    assert!(btrfs.ours(&top(), &fs()).unwrap().is_empty());
    assert_eq!(btrfs.ours(&top(), &other).unwrap(), [planted]);
}

#[test]
fn the_mounts_of_runs_are_listed_by_their_names_under_the_folder_only() {
    let mut btrfs = btrfs();
    btrfs.plant_top(&fs(), &top());
    btrfs.plant_top(&fs(), Path::new("/run/sysdeck-backup-mnt/00000000000000cd"));
    btrfs.plant_top(&fs(), Path::new("/run/sysdeck-backup-mnt/not-a-run"));
    btrfs.plant_top(
        &fs(),
        Path::new("/run/sysdeck-backup-mnt/00000000000000ee/deeper"),
    );
    btrfs.plant_top(&fs(), Path::new("/elsewhere/00000000000000ff"));
    let found = btrfs.mounted(Path::new(RUN_DIR)).unwrap();
    let seen: Vec<(String, bool)> = found.iter().map(|m| (m.run.to_string(), m.top)).collect();
    assert_eq!(
        seen,
        [
            ("00000000000000ab".to_owned(), true),
            ("00000000000000cd".to_owned(), false)
        ]
    );
}

#[test]
fn somebody_changes_a_subvolume_at_the_step_that_is_said_and_only_then() {
    for (change, check) in [
        (Change::Replaced, 0),
        (Change::Nested, 1),
        (Change::MountedInside, 2),
    ] {
        let mut btrfs = mounted();
        btrfs.change_at("inspect", 2, &fs(), &path("@home"), change);
        assert_eq!(
            btrfs.inspect(&top(), &fs(), &path("@home")),
            Ok(plain()),
            "not yet"
        );
        let changed = btrfs.inspect(&top(), &fs(), &path("@home")).unwrap();
        match check {
            0 => assert_ne!(changed.uuid, uuid(HOME)),
            1 => assert_eq!(changed.nested, 1),
            _ => assert_eq!(changed.mounted_inside, 1),
        }
        assert_eq!(
            btrfs.inspect(&top(), &fs(), &path("@home")).unwrap(),
            changed,
            "it stays changed"
        );
    }
}

#[test]
fn a_step_that_is_made_to_fail_fails_until_it_is_healed_and_is_logged() {
    let mut btrfs = mounted();
    btrfs.fail("inspect", RunnerError::TimedOut);
    assert_eq!(
        btrfs.inspect(&top(), &fs(), &path("@home")),
        Err(RunnerError::TimedOut)
    );
    btrfs.heal("inspect");
    assert!(btrfs.inspect(&top(), &fs(), &path("@home")).is_ok());
    assert_eq!(steps(&btrfs), ["mount_top", "inspect", "inspect"]);
    btrfs.plant_foreign("x/y");
    assert!(btrfs.foreign().contains("x/y"));
}

#[test]
fn the_script_of_commands_answers_in_order_and_says_what_it_was_not_told() {
    use sysdeck_backup_btrfs::{Call, Exec, ExecError, FakeExec, Output};
    let a = Call::list(Path::new("/a")).unwrap();
    let b = Call::list(Path::new("/b")).unwrap();
    let mut exec = FakeExec::new()
        .expect(a.clone(), Ok(Output::ok("one")))
        .expect(b.clone(), Err(ExecError::TimedOut));
    assert_eq!(exec.left(), 2);
    assert_eq!(exec.run(&b), Err(ExecError::Spawn), "not the next one");
    assert_eq!((exec.left(), exec.unexpected.len()), (2, 1));
    assert_eq!(exec.run(&a), Ok(Output::ok("one")));
    assert_eq!(exec.left(), 1);
    assert_eq!(exec.run(&b), Err(ExecError::TimedOut));
    assert_eq!(exec.left(), 0);
    assert_eq!(exec.run(&a), Err(ExecError::Spawn), "nothing was told");
    assert_eq!((exec.seen.len(), exec.unexpected.len()), (4, 2));
    assert_eq!(
        Output::failed(),
        Output {
            success: false,
            stdout: String::new()
        }
    );
}

#[test]
fn what_the_fake_makes_has_the_numbers_it_says_and_a_uuid_is_text_that_reads_back() {
    let mut btrfs = mounted();
    let first = btrfs
        .create(&top(), &fs(), &path("@home"), &plain().pin(), &name())
        .unwrap();
    assert_eq!(
        (first.id, first.uuid.as_str()),
        (1001, "00000000-0000-0000-0000-0000000003e9")
    );
    assert_eq!(
        first.uuid.to_string(),
        "00000000-0000-0000-0000-0000000003e9"
    );
    let second_name =
        sysdeck_backup_snap::SnapshotName::new(NOW + 1, sysdeck_backup_snap::RunId::new(2))
            .unwrap();
    let second = btrfs
        .create(&top(), &fs(), &path("@home"), &plain().pin(), &second_name)
        .unwrap();
    assert_eq!(
        (second.id, second.uuid.as_str()),
        (1002, "00000000-0000-0000-0000-0000000003ea")
    );
    assert_eq!(uuid(HOME).as_str(), HOME);
    assert_eq!(uuid(HOME).to_string(), HOME);
    assert!(sysdeck_backup_btrfs::SubvolUuid::new(&HOME.to_uppercase()).is_err());
}

#[test]
fn what_a_subvolume_is_told_apart_by_is_its_id_and_its_uuid_and_nothing_else() {
    let pin = plain().pin();
    assert_eq!((pin.id, &pin.uuid), (256, &uuid(HOME)));
    let mut changed = plain();
    changed.free = 1;
    changed.nested = 4;
    assert_eq!(
        changed.pin(),
        pin,
        "the room and the rest are not the identity"
    );
    changed.uuid = uuid(NESTED);
    assert_ne!(changed.pin(), pin);
}

#[test]
fn a_subvolume_is_read_only_through_the_top_level_of_the_file_system_that_was_said() {
    let mut btrfs = mounted();
    let other = FsUuid::new("11111111-2222-3333-4444-555555555555").unwrap();
    assert_eq!(
        btrfs.inspect(&top(), &other, &path("@home")),
        Err(RunnerError::Failed)
    );
    assert!(btrfs.inspect(&top(), &fs(), &path("@home")).is_ok());
}
