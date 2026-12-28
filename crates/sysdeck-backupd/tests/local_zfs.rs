//! `Local` with datasets in the list of root's: they are listed as sources. The sweep of them is the
//! driver's (`sysdeck-backup-cycle/tests/swept.rs`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_cycle::Paths;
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
