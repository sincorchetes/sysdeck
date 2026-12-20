#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use sysdeck_backup_btrfs::{BtrfsRunner, FakeBtrfs, Inspection, SnapRef, SubvolUuid};
use sysdeck_backup_btrfs_run::Rooted;
use sysdeck_backup_snap::{FsUuid, RunId, RunnerError, SnapshotName, SubvolumePath};
use sysdeck_testutil::TempDir;

const FS: &str = "d850e6f5-459f-44da-b3be-9a0168fd2c10";
const HOME: &str = "1aa71392-2c05-d64a-a03f-37245336b958";

fn fs_id() -> FsUuid {
    FsUuid::new(FS).unwrap()
}

fn path(text: &str) -> SubvolumePath {
    SubvolumePath::new(text).unwrap()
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

fn snap() -> SnapRef {
    SnapRef {
        fs: fs_id(),
        name: SnapshotName::new(1_800_000_000, RunId::new(0xab)).unwrap(),
        id: 300,
        uuid: SubvolUuid::new("00000000-0000-0000-0000-000000000009").unwrap(),
        parent: SubvolUuid::new(HOME).unwrap(),
    }
}

fn rooted(root: &Path) -> Rooted<FakeBtrfs> {
    let fake = FakeBtrfs::new().with_subvolume(&fs_id(), &path("@home"), plain());
    Rooted::new(fake, root)
}

fn top_in(root: &Path) -> PathBuf {
    root.join("00000000000000ab-top")
}

fn at_in(root: &Path) -> PathBuf {
    root.join("00000000000000ab")
}

#[test]
fn the_top_level_and_a_snapshot_are_mounted_in_folders_made_for_them_that_go_with_the_mounts() {
    let root = TempDir::new("btrfs-rooted");
    let (top, at) = (top_in(root.path()), at_in(root.path()));
    let mut runner = rooted(root.path());
    assert_eq!(runner.mount_top(&fs_id(), &top), Ok(()));
    assert_eq!(
        fs::metadata(&top).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert!(runner.inspect(&top, &fs_id(), &path("@home")).is_ok());
    let made = runner
        .create(&top, &fs_id(), &path("@home"), &plain().pin(), &snap().name)
        .unwrap();
    assert_eq!(runner.mount_snapshot(&top, &made, &at), Ok(()));
    assert_eq!(
        fs::metadata(&at).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(runner.ours(&top, &fs_id()).unwrap().len(), 1);
    assert_eq!(runner.unmount(&at), Ok(()));
    assert!(!at.exists());
    assert_eq!(runner.destroy(&top, &made), Ok(()));
    assert_eq!(runner.unmount(&top), Ok(()));
    assert!(!top.exists());
}

#[test]
fn nothing_is_made_or_read_outside_the_folder_or_under_a_name_that_is_not_a_run() {
    let root = TempDir::new("btrfs-rooted-out");
    let other = TempDir::new("btrfs-rooted-other");
    let mut runner = rooted(root.path());
    let places = [
        other.path().join("00000000000000ab-top"),
        root.path().to_path_buf(),
        root.path().join("a/00000000000000ab-top"),
        root.path().join("00000000000000ab-top/x"),
        root.path().join("00000000000000ab-top/.."),
        root.path().join("00000000000000AB-top"),
        root.path().join("000000000000ab-top"),
        root.path().join("00000000000000ab-tops"),
        root.path().join("00000000000000ab-"),
        root.path().join("-top"),
        root.path().join("00000000000000ab"),
        root.path().join("sweep-top"),
        PathBuf::from("/"),
        PathBuf::from("/home"),
        PathBuf::from("/proc"),
    ];
    for top in &places {
        assert_eq!(
            runner.mount_top(&fs_id(), top),
            Err(RunnerError::Failed),
            "{top:?}"
        );
        assert!(
            runner.inspect(top, &fs_id(), &path("@home")).is_err(),
            "{top:?}"
        );
        assert!(runner.ours(top, &fs_id()).is_err(), "{top:?}");
        assert!(runner.destroy(top, &snap()).is_err(), "{top:?}");
        assert!(
            runner
                .create(top, &fs_id(), &path("@home"), &plain().pin(), &snap().name)
                .is_err(),
            "{top:?}"
        );
    }
    let top = top_in(root.path());
    runner.mount_top(&fs_id(), &top).unwrap();
    for at in &places {
        assert!(runner.mount_snapshot(&top, &snap(), at).is_err(), "{at:?}");
    }
    // The top level is not a place for a snapshot, and a snapshot is not a place for a top level.
    assert!(
        runner
            .mount_snapshot(&top, &snap(), &top_in(root.path()))
            .is_err()
    );
    assert_eq!(
        runner.mount_top(&fs_id(), &at_in(root.path())),
        Err(RunnerError::Failed)
    );
    for at in ["/", "/proc", "/home"] {
        assert_eq!(
            runner.unmount(Path::new(at)),
            Err(RunnerError::Failed),
            "{at}"
        );
    }
    assert!(fs::read_dir(other.path()).unwrap().next().is_none());
}

#[test]
fn the_runs_are_listed_only_for_the_folder_of_the_runs() {
    let root = TempDir::new("btrfs-rooted-list");
    let mut runner = rooted(root.path());
    assert_eq!(runner.mounted(root.path()), Ok(vec![]));
    assert_eq!(runner.mounted(Path::new("/")), Err(RunnerError::Failed));
    assert_eq!(
        runner.mounted(&root.path().join("x")),
        Err(RunnerError::Failed)
    );
    assert_eq!(
        runner.mounted(root.path().parent().unwrap()),
        Err(RunnerError::Failed)
    );
}

#[test]
fn a_place_that_is_there_is_busy_and_is_left_alone_and_a_mount_that_fails_leaves_no_folder() {
    let root = TempDir::new("btrfs-rooted-busy");
    let top = top_in(root.path());
    fs::create_dir(&top).unwrap();
    fs::write(top.join("keep"), "x").unwrap();
    let mut runner = rooted(root.path());
    assert_eq!(runner.mount_top(&fs_id(), &top), Err(RunnerError::Busy));
    assert!(top.join("keep").exists());
    let mut broken = rooted(root.path());
    let other = root.path().join("00000000000000cd-top");
    broken
        .mount_top(&fs_id(), &top_in(&root.path().join("x")))
        .unwrap_err();
    let unknown = FsUuid::new("11111111-2222-3333-4444-555555555555").unwrap();
    assert_eq!(broken.mount_top(&unknown, &other), Err(RunnerError::Failed));
    assert!(!other.exists(), "a mount that fails leaves no folder");
    let at = at_in(root.path());
    let mut fresh = rooted(root.path());
    fresh
        .mount_top(&fs_id(), &root.path().join("00000000000000ef-top"))
        .unwrap();
    assert_eq!(
        fresh.mount_snapshot(&root.path().join("00000000000000ef-top"), &snap(), &at),
        Err(RunnerError::Failed),
        "the snapshot is not there"
    );
    assert!(!at.exists());
}

#[test]
fn unmounting_what_is_not_mounted_is_gone_and_takes_the_empty_folder_away() {
    let root = TempDir::new("btrfs-rooted-gone");
    let top = top_in(root.path());
    let mut runner = rooted(root.path());
    assert_eq!(runner.unmount(&top), Err(RunnerError::Gone), "no folder");
    fs::create_dir(&top).unwrap();
    assert_eq!(
        runner.unmount(&top),
        Err(RunnerError::Gone),
        "an empty folder"
    );
    assert!(!top.exists());
}

#[test]
fn a_folder_that_cannot_be_taken_away_is_still_a_mount_and_is_busy() {
    for (why, answer) in [
        (RunnerError::Failed, RunnerError::Busy),
        (RunnerError::TimedOut, RunnerError::TimedOut),
    ] {
        let root = TempDir::new("btrfs-rooted-held");
        let top = top_in(root.path());
        let mut fake = FakeBtrfs::new().with_subvolume(&fs_id(), &path("@home"), plain());
        fake.fail("unmount", why);
        let mut runner = Rooted::new(fake, root.path());
        runner.mount_top(&fs_id(), &top).unwrap();
        fs::write(top.join("inside"), "x").unwrap();
        assert_eq!(runner.unmount(&top), Err(answer));
        assert!(top.exists());
    }
}
