#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use sysdeck_backup_btrfs::{BtrfsRunner, FakeBtrfs, Inspection, SubvolUuid};
use sysdeck_backup_btrfs_run::{Allowed, load_subvolumes};
use sysdeck_backup_snap::{FsUuid, RunId, RunnerError, SnapshotName, SubvolumePath};
use sysdeck_testutil::TempDir;

const FS: &str = "d850e6f5-459f-44da-b3be-9a0168fd2c10";
const OTHER: &str = "11111111-2222-3333-4444-555555555555";
const HOME: &str = "1aa71392-2c05-d64a-a03f-37245336b958";

fn fs_id(text: &str) -> FsUuid {
    FsUuid::new(text).unwrap()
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

fn top() -> PathBuf {
    PathBuf::from("/run/sysdeck-backup-mnt/00000000000000ab-top")
}

fn world() -> FakeBtrfs {
    let mut fake = FakeBtrfs::new()
        .with_subvolume(&fs_id(FS), &path("@home"), plain())
        .with_subvolume(&fs_id(FS), &path("@other"), plain());
    fake.mount_top(&fs_id(FS), &top()).unwrap();
    fake
}

fn file(text: &str) -> (TempDir, PathBuf) {
    let dir = TempDir::new("btrfs-run-list");
    let path = dir.path().join("volumes");
    fs::write(&path, text).unwrap();
    (dir, path)
}

fn name() -> SnapshotName {
    SnapshotName::new(1_800_000_000, RunId::new(0xab)).unwrap()
}

#[test]
fn only_a_subvolume_of_the_list_is_read_or_made_a_snapshot_of_and_only_in_its_file_system() {
    let mut allowed = Allowed::new(world(), vec![(fs_id(FS), path("@home"))]);
    assert!(allowed.inspect(&top(), &fs_id(FS), &path("@home")).is_ok());
    let pin = plain().pin();
    assert!(
        allowed
            .create(&top(), &fs_id(FS), &path("@home"), &pin, &name())
            .is_ok()
    );
    assert_eq!(
        allowed.inspect(&top(), &fs_id(FS), &path("@other")),
        Err(RunnerError::Failed),
        "a subvolume that is not on the list"
    );
    assert_eq!(
        allowed.inspect(&top(), &fs_id(OTHER), &path("@home")),
        Err(RunnerError::Failed),
        "the name of a file system that is not on the list"
    );
    let second = SnapshotName::new(1_800_000_001, RunId::new(2)).unwrap();
    assert_eq!(
        allowed.create(&top(), &fs_id(FS), &path("@other"), &pin, &second),
        Err(RunnerError::Failed)
    );
    assert_eq!(
        allowed.create(&top(), &fs_id(OTHER), &path("@home"), &pin, &second),
        Err(RunnerError::Failed)
    );
}

#[test]
fn what_is_done_to_a_snapshot_of_ours_does_not_need_the_subvolume_to_be_listed() {
    let snap = sysdeck_backup_btrfs::SnapRef {
        fs: fs_id(FS),
        name: name(),
        id: 300,
        uuid: SubvolUuid::new("00000000-0000-0000-0000-000000000009").unwrap(),
        parent: SubvolUuid::new(HOME).unwrap(),
    };
    // Planted by a run that is gone, with the mount it had.
    let at = Path::new("/run/sysdeck-backup-mnt/00000000000000ab");
    let mut fake = world();
    fake.plant(&snap, Some(at), None);
    let mut allowed = Allowed::new(fake, Vec::new());
    assert_eq!(allowed.ours(&top(), &fs_id(FS)).unwrap().len(), 1);
    assert_eq!(
        allowed
            .mounted(Path::new("/run/sysdeck-backup-mnt"))
            .unwrap()
            .len(),
        2,
        "the mount of the snapshot and the top level"
    );
    assert_eq!(allowed.unmount(at), Ok(()));
    assert_eq!(allowed.mount_snapshot(&top(), &snap, at), Ok(()));
    assert_eq!(allowed.unmount(at), Ok(()));
    assert_eq!(allowed.destroy(&top(), &snap), Ok(()));
    assert!(allowed.ours(&top(), &fs_id(FS)).unwrap().is_empty());
    let other_top = Path::new("/run/sysdeck-backup-mnt/00000000000000cd-top");
    assert_eq!(
        allowed.mount_top(&fs_id(FS), other_top),
        Ok(()),
        "the top level is mounted for any file system"
    );
}

#[test]
fn the_list_gives_its_subvolumes_with_their_file_system_and_leaves_volumes_and_datasets_to_the_others()
 {
    let text =
        format!("vg/data\nzfs:tank/home /h\nbtrfs:{FS}/@home /home\n\nbtrfs:{OTHER}/@/var\n");
    let (_dir, list) = file(&text);
    assert_eq!(
        load_subvolumes(&list).unwrap(),
        vec![(fs_id(FS), path("@home")), (fs_id(OTHER), path("@/var"))]
    );
}

#[test]
fn a_list_that_is_not_one_is_not_read() {
    for text in [
        format!("btrfs:{FS}/../x\n"),
        format!("btrfs:{FS}\n"),
        "btrfs:nope/@home\n".to_owned(),
        format!("btrfs:{FS}/@home\nbtrfs:{FS}/@home\n"),
        "nonsense\n".to_owned(),
    ] {
        let (_dir, list) = file(&text);
        assert!(load_subvolumes(&list).is_err(), "{text:?}");
    }
    let (_dir, big) = file(&format!("btrfs:{FS}/@home\n{}", "\n".repeat(65_536)));
    assert!(load_subvolumes(&big).is_err());
    let line = format!("btrfs:{FS}/@home\n");
    let (_dir, exact) = file(&format!("{line}{}", "\n".repeat(65_536 - line.len())));
    assert_eq!(
        load_subvolumes(&exact).unwrap().len(),
        1,
        "exactly the most is read"
    );
    assert!(load_subvolumes(Path::new("/nonexistent/list")).is_err());
}

#[test]
fn a_link_in_the_place_of_the_list_is_not_followed() {
    let (dir, list) = file(&format!("btrfs:{FS}/@home\n"));
    let link = dir.path().join("link");
    symlink(&list, &link).unwrap();
    assert!(load_subvolumes(&link).is_err());
    assert!(load_subvolumes(&list).is_ok());
}

#[test]
fn the_top_level_is_mounted_through_the_class_for_any_file_system_and_then_it_can_be_read() {
    let fake = FakeBtrfs::new().with_subvolume(&fs_id(FS), &path("@home"), plain());
    let mut allowed = Allowed::new(fake, vec![(fs_id(FS), path("@home"))]);
    assert_eq!(
        allowed.inspect(&top(), &fs_id(FS), &path("@home")),
        Err(RunnerError::Failed),
        "nothing is mounted yet"
    );
    assert_eq!(allowed.mount_top(&fs_id(FS), &top()), Ok(()));
    assert!(allowed.inspect(&top(), &fs_id(FS), &path("@home")).is_ok());
    assert_eq!(
        allowed.mount_top(&fs_id(FS), &top()),
        Err(RunnerError::Busy)
    );
}
