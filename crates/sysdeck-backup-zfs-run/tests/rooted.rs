#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::Path;

use sysdeck_backup_snap::{RunId, RunnerError, SnapshotName, ZfsName};
use sysdeck_backup_zfs::{CanMount, FakeZfs, Inspection, SnapRef, Snapshot, ZfsRunner};
use sysdeck_backup_zfs_run::Rooted;
use sysdeck_testutil::TempDir;

fn snap() -> SnapRef {
    SnapRef {
        snapshot: Snapshot::new(
            ZfsName::new("tank/home").unwrap(),
            SnapshotName::new(1_800_000_000, RunId::new(0xab)).unwrap(),
        ),
        guid: 5,
    }
}

fn rooted(root: &Path) -> Rooted<FakeZfs> {
    rooted_failing(root, None)
}

fn rooted_failing(root: &Path, unmount: Option<RunnerError>) -> Rooted<FakeZfs> {
    let mut fake = FakeZfs::new().with_dataset(
        &ZfsName::new("tank/home").unwrap(),
        Inspection {
            filesystem: true,
            guid: 1,
            available: 1 << 40,
            canmount: CanMount::On,
            encrypted: false,
            key_loaded: false,
        },
    );
    fake.plant(&snap(), false, None);
    if let Some(why) = unmount {
        fake.fail("unmount", why);
    }
    Rooted::new(fake, root)
}

#[test]
fn a_snapshot_is_mounted_in_a_folder_made_for_it_and_that_goes_with_the_mount() {
    let root = TempDir::new("zfs-run-root");
    let at = root.path().join("00ab");
    let mut runner = rooted(root.path());
    assert_eq!(runner.mount(&snap(), &at), Ok(()));
    assert!(at.is_dir());
    assert_eq!(
        std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&at).unwrap().permissions()) & 0o777,
        0o700
    );
    assert_eq!(runner.unmount(&at), Ok(()));
    assert!(!at.exists());
}

#[test]
fn nothing_is_mounted_or_unmounted_outside_the_folder_or_deeper_than_its_children() {
    let root = TempDir::new("zfs-run-root");
    let other = TempDir::new("zfs-run-other");
    let mut runner = rooted(root.path());
    let places = [
        other.path().join("x"),
        root.path().to_path_buf(),
        root.path().join("a").join("b"),
        root.path().join("a").join(".."),
        root.path().join(".."),
        Path::new("/").to_path_buf(),
        Path::new("/home").to_path_buf(),
    ];
    for at in &places {
        assert_eq!(
            runner.mount(&snap(), at),
            Err(RunnerError::Failed),
            "{at:?}"
        );
        assert_eq!(runner.unmount(at), Err(RunnerError::Failed), "{at:?}");
    }
    assert!(fs::read_dir(other.path()).unwrap().next().is_none());
    assert!(fs::read_dir(root.path()).unwrap().next().is_none());
}

#[test]
fn a_place_that_is_already_there_is_busy_and_is_left_alone() {
    let root = TempDir::new("zfs-run-root");
    let at = root.path().join("00ab");
    fs::create_dir(&at).unwrap();
    fs::write(at.join("keep"), "x").unwrap();
    let mut runner = rooted(root.path());
    assert_eq!(runner.mount(&snap(), &at), Err(RunnerError::Busy));
    assert!(at.join("keep").exists());
}

#[test]
fn a_mount_that_fails_leaves_no_folder_behind() {
    let root = TempDir::new("zfs-run-root");
    let at = root.path().join("00ab");
    let mut runner = rooted(root.path());
    let mut gone = snap();
    gone.guid = 6;
    assert_eq!(runner.mount(&gone, &at), Err(RunnerError::Failed));
    assert!(!at.exists());
}

#[test]
fn unmounting_what_is_not_mounted_is_gone_and_takes_the_empty_folder_away() {
    let root = TempDir::new("zfs-run-root");
    let at = root.path().join("00ab");
    let mut runner = rooted(root.path());
    assert_eq!(runner.unmount(&at), Err(RunnerError::Gone), "no folder");
    fs::create_dir(&at).unwrap();
    assert_eq!(
        runner.unmount(&at),
        Err(RunnerError::Gone),
        "an empty folder"
    );
    assert!(!at.exists());
}

#[test]
fn a_folder_that_cannot_be_taken_away_is_still_a_mount_and_is_busy() {
    for (why, answer) in [
        (RunnerError::Failed, RunnerError::Busy),
        (RunnerError::TimedOut, RunnerError::TimedOut),
    ] {
        let root = TempDir::new("zfs-run-root");
        let at = root.path().join("00ab");
        let mut runner = rooted_failing(root.path(), Some(why));
        assert_eq!(runner.mount(&snap(), &at), Ok(()));
        fs::write(at.join("inside"), "x").unwrap();
        assert_eq!(runner.unmount(&at), Err(answer));
        assert!(at.exists());
    }
}

#[test]
fn what_is_done_to_a_snapshot_goes_through_to_zfs_and_is_what_zfs_answers() {
    let root = TempDir::new("zfs-run-root");
    let mut runner = rooted(root.path());
    let dataset = ZfsName::new("tank/home").unwrap();
    assert_eq!(
        runner.release(&snap()),
        Err(RunnerError::Gone),
        "not held yet"
    );
    assert_eq!(runner.hold(&snap()), Ok(()));
    assert_eq!(runner.release(&snap()), Ok(()));
    assert_eq!(
        runner.release(&snap()),
        Err(RunnerError::Gone),
        "released once"
    );
    assert_eq!(runner.ours(&dataset).unwrap(), vec![snap()]);
    assert_eq!(runner.destroy(&snap()), Ok(()));
    assert!(
        runner.ours(&dataset).unwrap().is_empty(),
        "it was destroyed"
    );
    assert_eq!(runner.destroy(&snap()), Err(RunnerError::Gone));
}
