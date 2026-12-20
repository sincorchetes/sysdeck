#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use sysdeck_backup_snap::{RunId, RunnerError, SnapshotName, ZfsName};
use sysdeck_backup_zfs::{CanMount, FakeZfs, Inspection, SnapRef, Snapshot, ZfsRunner};
use sysdeck_backup_zfs_run::{Allowed, load_datasets};
use sysdeck_testutil::TempDir;

fn name(text: &str) -> ZfsName {
    ZfsName::new(text).unwrap()
}

fn plain() -> Inspection {
    Inspection {
        filesystem: true,
        guid: 7,
        available: 1 << 40,
        canmount: CanMount::On,
        encrypted: false,
        key_loaded: false,
    }
}

fn snapshot_name() -> SnapshotName {
    SnapshotName::new(1_800_000_000, RunId::new(0xab)).unwrap()
}

fn runner() -> Allowed<FakeZfs> {
    let fake = FakeZfs::new()
        .with_dataset(&name("tank/home"), plain())
        .with_dataset(&name("tank/other"), plain());
    Allowed::new(fake, vec![name("tank/home")])
}

fn file(text: &str) -> (TempDir, std::path::PathBuf) {
    let dir = TempDir::new("zfs-run-list");
    let path = dir.path().join("volumes");
    fs::write(&path, text).unwrap();
    (dir, path)
}

#[test]
fn only_a_dataset_of_the_list_is_read_or_made_a_snapshot_of() {
    let mut allowed = runner();
    assert!(allowed.inspect(&name("tank/home")).is_ok());
    assert!(allowed.create(&name("tank/home"), &snapshot_name()).is_ok());
    assert_eq!(
        allowed.inspect(&name("tank/other")),
        Err(RunnerError::Failed)
    );
    assert_eq!(
        allowed.create(&name("tank/other"), &snapshot_name()),
        Err(RunnerError::Failed)
    );
}

#[test]
fn what_is_done_to_a_snapshot_of_ours_does_not_need_the_dataset_to_be_listed() {
    let snap = SnapRef {
        snapshot: Snapshot::new(name("tank/gone"), snapshot_name()),
        guid: 5,
    };
    let mut fake = FakeZfs::new().with_dataset(&name("tank/gone"), plain());
    fake.plant(&snap, false, None);
    let mut allowed = Allowed::new(fake, Vec::new());
    assert!(allowed.hold(&snap).is_ok());
    assert!(allowed.release(&snap).is_ok());
    assert_eq!(allowed.ours(&name("tank/gone")).unwrap().len(), 1);
    assert!(allowed.mount(&snap, Path::new("/run/x")).is_ok());
    assert!(allowed.unmount(Path::new("/run/x")).is_ok());
    assert!(allowed.destroy(&snap).is_ok());
    assert!(allowed.ours(&name("tank/gone")).unwrap().is_empty());
}

#[test]
fn the_list_gives_its_datasets_and_leaves_the_volumes_of_lvm_to_the_other_class() {
    let (_dir, path) = file("vg/data\nzfs:tank/home\n\nzfs:tank/a/b\n");
    assert_eq!(
        load_datasets(&path).unwrap(),
        vec![name("tank/home"), name("tank/a/b")]
    );
}

#[test]
fn a_list_with_subvolumes_is_read_and_they_are_left_to_the_classes_of_btrfs() {
    let uuid = "d850e6f5-459f-44da-b3be-9a0168fd2c10";
    let (_dir, path) = file(&format!(
        "vg/data\nbtrfs:{uuid}/@home /home\nzfs:tank/home\n"
    ));
    assert_eq!(load_datasets(&path).unwrap(), vec![name("tank/home")]);
}

#[test]
fn a_list_that_is_not_one_is_not_read() {
    for text in ["zfs:tank/../x\n", "zfs:-x/y\n", "nonsense\n"] {
        let (_dir, path) = file(text);
        assert!(load_datasets(&path).is_err(), "{text:?}");
    }
    let (_dir, path) = file(&"zfs:tank/home\n".repeat(5000));
    assert!(load_datasets(&path).is_err());
    assert!(load_datasets(Path::new("/nonexistent/list")).is_err());
}

#[test]
fn a_link_in_the_place_of_the_list_is_not_followed() {
    let (dir, path) = file("zfs:tank/home\n");
    let link = dir.path().join("link");
    symlink(&path, &link).unwrap();
    assert!(load_datasets(&link).is_err());
    assert!(load_datasets(&path).is_ok());
}

#[test]
fn a_list_of_exactly_the_largest_size_is_read_and_one_byte_more_is_not() {
    let line = "zfs:tank/home\n";
    let padded = |size: usize| format!("{line}{}", "\n".repeat(size - line.len()));
    let (_dir, path) = file(&padded(65_536));
    assert_eq!(load_datasets(&path).unwrap(), vec![name("tank/home")]);
    let (_dir, path) = file(&padded(65_537));
    assert!(load_datasets(&path).is_err());
}
