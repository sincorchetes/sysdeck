//! `Local` with datasets in the list of root's: they are listed as sources, and the sweep goes
//! through the classes of ZFS as well as through the classes of LVM.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::os::unix::net::UnixListener;
use std::sync::{Arc, Mutex};

use sysdeck_backup_cycle::Paths;
use sysdeck_backup_snap::{
    FakeRunner, FsKind, Inspection, Layer, LvRef, LvUuid, LvmName, RunId, SnapshotName, ZfsName,
};
use sysdeck_backup_wire::{Class, serve, serve_zfs};
use sysdeck_backup_zfs::{CanMount, FakeZfs, SnapRef, Snapshot};
use sysdeck_backupd::runs::{Local, Runs, Unreachable};
use sysdeck_testutil::TempDir;

fn place(volumes: &str) -> (TempDir, Paths) {
    let dir = TempDir::new("backupd-zfs");
    let at = |p: &str| dir.path().join(p);
    let paths = Paths {
        state_dir: at("state"),
        mount_root: at("mnt"),
        snapshot_socket: at("snapshot.sock"),
        mount_socket: at("mount.sock"),
        zfs_snapshot_socket: at("zfs-snapshot.sock"),
        zfs_mount_socket: at("zfs-mount.sock"),
        btrfs_snapshot_socket: at("btrfs-snapshot.sock"),
        btrfs_mount_socket: at("btrfs-mount.sock"),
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
    let origin = Inspection {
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

fn zfs_classes(paths: &Paths, zfs: &Arc<Mutex<FakeZfs>>) {
    for (path, class) in [
        (&paths.zfs_snapshot_socket, Class::ZfsSnapshot),
        (&paths.zfs_mount_socket, Class::ZfsMount),
    ] {
        let listener = UnixListener::bind(path).unwrap();
        let zfs = Arc::clone(zfs);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = serve_zfs(class, &stream, &stream, &mut *zfs.lock().unwrap());
            }
        });
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_sources_are_the_volumes_and_the_datasets_in_the_order_of_the_file() {
    let (_dir, paths) = place("zfs:tank/home /home\nvg0/data\n# a comment\nzfs:tank/a/b\n");
    let local = Local::new(paths.clone());
    assert_eq!(
        local.volumes().await.unwrap(),
        ["zfs:tank/home", "vg0/data", "zfs:tank/a/b"]
    );
    std::fs::write(&paths.volumes, "zfs:tank/../x\n").unwrap();
    assert_eq!(local.volumes().await, Err(Unreachable));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sweep_with_a_dataset_says_the_counts_of_both_layers_and_without_one_only_those_of_lvm() {
    let (_dir, paths) = place("vg0/data\nzfs:tank/home\n");
    let local = Local::new(paths.clone());
    lvm_classes(&paths);
    // The classes of ZFS are not there: the dataset cannot be read, and the counts say so.
    assert_eq!(
        local.sweep().await.unwrap(),
        "removed=0 unmounted=0 kept=0 failed=0 lookalikes=0 journals=0 zfs removed=0 kept=0 unread=1"
    );
    let dataset = ZfsName::new("tank/home").unwrap();
    let zfs = Arc::new(Mutex::new(FakeZfs::new().with_dataset(
        &dataset,
        sysdeck_backup_zfs::Inspection {
            filesystem: true,
            guid: 7,
            available: 10 << 30,
            canmount: CanMount::On,
            encrypted: false,
            key_loaded: false,
        },
    )));
    let orphan = SnapRef {
        snapshot: Snapshot::new(
            dataset,
            SnapshotName::new(1_800_000_000, RunId::new(0xab)).unwrap(),
        ),
        guid: 9,
    };
    zfs.lock().unwrap().plant(&orphan, true, None);
    zfs_classes(&paths, &zfs);
    assert_eq!(
        local.sweep().await.unwrap(),
        "removed=0 unmounted=0 kept=0 failed=0 lookalikes=0 journals=0 zfs removed=1 kept=0 unread=0"
    );
    assert!(zfs.lock().unwrap().snapshots().is_empty());
    std::fs::write(&paths.volumes, "vg0/data\n").unwrap();
    assert_eq!(
        local.sweep().await.unwrap(),
        "removed=0 unmounted=0 kept=0 failed=0 lookalikes=0 journals=0",
        "no dataset in the list, nothing said of ZFS"
    );
}
