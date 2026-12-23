//! `Local` with subvolumes in the list of root's: they are listed as sources, and the sweep goes
//! through the classes of Btrfs as well as through the classes of LVM.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::os::unix::net::UnixListener;
use std::sync::{Arc, Mutex};

use sysdeck_backup_btrfs::{FakeBtrfs, Inspection, SnapRef, SubvolUuid};
use sysdeck_backup_cycle::Paths;
use sysdeck_backup_snap::{
    FakeRunner, FsKind, FsUuid, Inspection as LvInspection, Layer, LvRef, LvUuid, LvmName, RunId,
    SnapshotName, SubvolumePath,
};
use sysdeck_backup_wire::{Class, serve, serve_btrfs};
use sysdeck_backupd::runs::{Local, Runs, Unreachable};
use sysdeck_testutil::TempDir;

const FS: &str = "d850e6f5-459f-44da-b3be-9a0168fd2c10";
const HOME: &str = "1aa71392-2c05-d64a-a03f-37245336b958";
const LVM_ONLY: &str = "removed=0 unmounted=0 kept=0 failed=0 lookalikes=0 journals=0";

fn place(volumes: &str) -> (TempDir, Paths) {
    let dir = TempDir::new("backupd-btrfs");
    let at = |p: &str| dir.path().join(p);
    let paths = Paths {
        state_dir: at("state"),
        mount_root: at("mnt"),
        snapshot_socket: at("snapshot.sock"),
        mount_socket: at("mount.sock"),
        zfs_snapshot_socket: at("zs.sock"),
        zfs_mount_socket: at("zm.sock"),
        btrfs_snapshot_socket: at("bs.sock"),
        btrfs_mount_socket: at("bm.sock"),
        cycle_socket: at("cycle.sock"),
        history: at("history"),
        volumes: at("volumes"),
        guests: at("guests"),
        guest_socket: at("guest.sock"),
    };
    for folder in [&paths.state_dir, &paths.mount_root, &paths.history] {
        std::fs::create_dir(folder).unwrap();
    }
    std::fs::write(&paths.volumes, volumes).unwrap();
    (dir, paths)
}

fn lvm_classes(paths: &Paths) {
    let origin = LvInspection {
        at: LvRef {
            vg: LvmName::new("vg0").unwrap(),
            lv: LvmName::new("data").unwrap(),
            uuid: LvUuid::new(&format!("{:038}", 1)).unwrap(),
        },
        bytes: 1 << 30,
        fs: FsKind::Xfs,
        layer: Layer::Classic,
        vg_free: 1 << 30,
        pool: None,
    };
    let fake = Arc::new(Mutex::new(FakeRunner::new(origin)));
    for (path, class) in [
        (&paths.snapshot_socket, Class::Snapshot),
        (&paths.mount_socket, Class::Mount),
    ] {
        let listener = UnixListener::bind(path).unwrap();
        let fake = Arc::clone(&fake);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = serve(class, &stream, &stream, &mut *fake.lock().unwrap());
            }
        });
    }
}

fn btrfs_classes(paths: &Paths, btrfs: &Arc<Mutex<FakeBtrfs>>) {
    for (path, class) in [
        (&paths.btrfs_snapshot_socket, Class::BtrfsSnapshot),
        (&paths.btrfs_mount_socket, Class::BtrfsMount),
    ] {
        let listener = UnixListener::bind(path).unwrap();
        let btrfs = Arc::clone(btrfs);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = serve_btrfs(class, &stream, &stream, &mut *btrfs.lock().unwrap());
            }
        });
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_sources_are_the_volumes_the_datasets_and_the_subvolumes_in_the_order_of_the_file() {
    let (_dir, paths) = place(&format!(
        "btrfs:{FS}/@home /home\nvg0/data\n# a comment\nzfs:tank/a\nbtrfs:{FS}/@/var\n"
    ));
    let local = Local::new(paths.clone());
    assert_eq!(
        local.volumes().await.unwrap(),
        [
            format!("btrfs:{FS}/@home"),
            "vg0/data".to_owned(),
            "zfs:tank/a".to_owned(),
            format!("btrfs:{FS}/@/var"),
        ]
    );
    std::fs::write(&paths.volumes, format!("btrfs:{FS}/../x\n")).unwrap();
    assert_eq!(local.volumes().await, Err(Unreachable));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sweep_with_a_subvolume_says_the_counts_of_both_layers_and_without_one_only_lvm() {
    let (_dir, paths) = place(&format!("vg0/data\nbtrfs:{FS}/@home\n"));
    let local = Local::new(paths.clone());
    lvm_classes(&paths);
    // The classes of Btrfs are not there: the file system cannot be read, and the counts say so.
    assert_eq!(
        local.sweep().await.unwrap(),
        format!("{LVM_ONLY} btrfs removed=0 unmounted=0 kept=0 unread=1")
    );
    let (fs, home) = (
        FsUuid::new(FS).unwrap(),
        SubvolumePath::new("@home").unwrap(),
    );
    let seen = Inspection {
        id: 256,
        uuid: SubvolUuid::new(HOME).unwrap(),
        writable: true,
        missing: 0,
        free: 1 << 40,
        unallocated: 1 << 39,
        metadata_free: 1 << 30,
        nested: 0,
        mounted_inside: 0,
    };
    let btrfs = Arc::new(Mutex::new(
        FakeBtrfs::new().with_subvolume(&fs, &home, seen),
    ));
    let orphan = SnapRef {
        fs,
        name: SnapshotName::new(1_800_000_000, RunId::new(0xab)).unwrap(),
        id: 300,
        uuid: SubvolUuid::new("01f21dd2-2be3-bf40-afdf-93d0f5391a09").unwrap(),
        parent: SubvolUuid::new(HOME).unwrap(),
    };
    btrfs.lock().unwrap().plant(&orphan, None, None);
    btrfs_classes(&paths, &btrfs);
    assert_eq!(
        local.sweep().await.unwrap(),
        format!("{LVM_ONLY} btrfs removed=1 unmounted=0 kept=0 unread=0")
    );
    assert!(btrfs.lock().unwrap().snapshots().is_empty());
    std::fs::write(&paths.volumes, "vg0/data\n").unwrap();
    assert_eq!(
        local.sweep().await.unwrap(),
        LVM_ONLY,
        "no subvolume in the list, nothing said of Btrfs"
    );
}
