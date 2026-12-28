//! `Local` with subvolumes in the list of root's: they are listed as sources. The sweep of them is
//! the driver's (`sysdeck-backup-cycle/tests/swept.rs`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_cycle::Paths;
use sysdeck_backupd::runs::{Local, Runs, Unreachable};
use sysdeck_testutil::TempDir;

const FS: &str = "d850e6f5-459f-44da-b3be-9a0168fd2c10";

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
