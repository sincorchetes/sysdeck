//! The two units of ZFS and what makes them different from the ones of LVM: they are the **only**
//! ones with `/dev/zfs`, and a unit of LVM never has it. What was measured is what these tests
//! keep (`nix/tests/backups-zfs.nix` measures the rest).

use sysdeck_backup_cycle::Paths;
use sysdeck_core::backups::BACKUPS_CLASS_GROUP;

const SNAPSHOT: &str =
    include_str!("../../../packaging/systemd/sysdeck-backup-run-zfs-snapshot@.service.in");
const SNAPSHOT_SOCKET: &str =
    include_str!("../../../packaging/systemd/sysdeck-backup-run-zfs-snapshot.socket");
const MOUNT: &str =
    include_str!("../../../packaging/systemd/sysdeck-backup-run-zfs-mount@.service.in");
const MOUNT_SOCKET: &str =
    include_str!("../../../packaging/systemd/sysdeck-backup-run-zfs-mount.socket");

/// Every other unit of the backups.
const OTHERS: [(&str, &str); 8] = [
    (
        "service",
        include_str!("../../../packaging/systemd/sysdeck-backupd.service.in"),
    ),
    (
        "cycle",
        include_str!("../../../packaging/systemd/sysdeck-backup-cycle@.service.in"),
    ),
    (
        "lvm snapshot",
        include_str!("../../../packaging/systemd/sysdeck-backup-run-snapshot@.service.in"),
    ),
    (
        "lvm mount",
        include_str!("../../../packaging/systemd/sysdeck-backup-run-mount@.service.in"),
    ),
    (
        "capture",
        include_str!("../../../packaging/systemd/sysdeck-backup-run-capture@.service.in"),
    ),
    (
        "restore",
        include_str!("../../../packaging/systemd/sysdeck-backup-run-restore@.service.in"),
    ),
    (
        "btrfs snapshot",
        include_str!("../../../packaging/systemd/sysdeck-backup-run-btrfs-snapshot@.service.in"),
    ),
    (
        "btrfs mount",
        include_str!("../../../packaging/systemd/sysdeck-backup-run-btrfs-mount@.service.in"),
    ),
];

fn has(unit: &str, line: &str) -> bool {
    unit.lines().any(|l| l == line)
}

fn lines_with<'a>(unit: &'a str, start: &str) -> Vec<&'a str> {
    unit.lines().filter(|l| l.starts_with(start)).collect()
}

#[test]
fn only_the_two_units_of_zfs_have_the_device_of_zfs_and_no_other_unit_of_the_backups_does() {
    for (name, unit) in OTHERS {
        assert!(
            !directives(unit).contains("zfs"),
            "{name} has to do with ZFS"
        );
    }
    for (name, unit) in [("snapshot", SNAPSHOT), ("mount", MOUNT)] {
        assert_eq!(
            lines_with(unit, "DeviceAllow="),
            ["DeviceAllow=/dev/zfs rw"],
            "{name}: the control node of ZFS and no disk"
        );
        assert!(has(unit, "DevicePolicy=closed"), "{name}");
    }
}

#[test]
fn the_units_of_lvm_keep_the_devices_of_lvm_and_none_other() {
    for (name, unit) in &OTHERS[2..4] {
        assert!(has(unit, "DeviceAllow=/dev/mapper/control rw"), "{name}");
        assert!(
            lines_with(unit, "DeviceAllow=")
                .iter()
                .all(|l| l.contains("mapper") || l.contains("block-")),
            "{name}"
        );
    }
}

#[test]
fn each_unit_of_zfs_holds_the_one_capability_and_no_other() {
    for (name, unit) in [("snapshot", SNAPSHOT), ("mount", MOUNT)] {
        assert!(has(unit, "CapabilityBoundingSet=CAP_SYS_ADMIN"), "{name}");
        assert_eq!(unit.matches("CAP_").count(), 1, "{name}");
        assert!(
            has(unit, "User=root") && has(unit, "NoNewPrivileges=true"),
            "{name}"
        );
        assert!(!unit.contains("AmbientCapabilities"), "{name}");
    }
}

#[test]
fn the_unit_outlives_the_longest_command_it_runs() {
    // 30 s to read and mark, 120 s to destroy, mount and unmount (`Deadlines::STANDARD`). A process
    // that does not die when its time is over must still not keep the unit for ever.
    let longest = sysdeck_backup_zfs_run::Deadlines::STANDARD.slow.as_secs();
    for (name, unit) in [("snapshot", SNAPSHOT), ("mount", MOUNT)] {
        let limit = lines_with(unit, "RuntimeMaxSec=");
        assert_eq!(limit.len(), 1, "{name}");
        let seconds: u64 = limit[0].split_once('=').unwrap().1.parse().unwrap();
        assert!(seconds > longest, "{name}: {seconds}");
        assert!(seconds <= 2 * longest, "{name}: not for ever: {seconds}");
    }
}

#[test]
fn each_class_runs_its_own_class_and_only_the_one_that_makes_snapshots_is_given_the_list() {
    let p = Paths::system();
    let start = |unit: &str| lines_with(unit, "ExecStart=")[0].to_owned();
    let (snapshot, mount) = (start(SNAPSHOT), start(MOUNT));
    assert!(
        snapshot.starts_with("ExecStart=@LIBEXECDIR@/sysdeck-backup-run-zfs zfs-snapshot "),
        "{snapshot}"
    );
    assert!(
        mount.starts_with("ExecStart=@LIBEXECDIR@/sysdeck-backup-run-zfs zfs-mount "),
        "{mount}"
    );
    assert!(
        snapshot.ends_with(&format!("--volumes {}", p.volumes.display())),
        "{snapshot}"
    );
    assert!(!mount.contains("--volumes"), "{mount}");
    assert!(
        mount.ends_with(&format!("--mount-root {}", p.mount_root.display())),
        "{mount}"
    );
    for line in [&snapshot, &mount] {
        assert!(line.contains("--bin-dir @TOOLDIR@"), "{line}");
    }
}

#[test]
fn the_class_that_mounts_has_no_namespace_that_the_mount_would_vanish_in() {
    for option in [
        "ProtectSystem",
        "ProtectHome",
        "PrivateTmp",
        "PrivateDevices",
        "PrivateMounts",
        "PrivateUsers",
        "PrivateNetwork",
        "PrivateIPC",
        "ProtectKernelTunables",
        "ProtectKernelModules",
        "ProtectKernelLogs",
        "ProtectControlGroups",
        "ProtectProc",
        "ReadOnlyPaths",
        "ReadWritePaths",
        "InaccessiblePaths",
        "TemporaryFileSystem",
        "BindPaths",
        "BindReadOnlyPaths",
        "MountFlags",
        "RootDirectory",
        "RootImage",
        "RuntimeDirectory",
        "StateDirectory",
        "CacheDirectory",
        "LogsDirectory",
        "ConfigurationDirectory",
        "RestrictNamespaces",
        "ProcSubset",
        "MountAPIVFS",
    ] {
        assert!(
            lines_with(MOUNT, &format!("{option}=")).is_empty(),
            "{option} in the unit that mounts"
        );
    }
    assert!(has(MOUNT, "SystemCallFilter=@system-service @mount"));
    assert!(
        !SNAPSHOT.contains("@mount"),
        "the class that does not mount cannot"
    );
}

#[test]
fn the_class_that_makes_snapshots_is_sandboxed_and_writes_nothing() {
    for line in [
        "ProtectSystem=strict",
        "ProtectHome=true",
        "PrivateTmp=true",
        "TemporaryFileSystem=/run/systemd:ro",
        "RestrictNamespaces=true",
        "ProtectProc=invisible",
        "SystemCallFilter=~kill tkill tgkill rt_sigqueueinfo rt_tgsigqueueinfo pidfd_send_signal",
    ] {
        assert!(has(SNAPSHOT, line), "{line}");
    }
    assert!(lines_with(SNAPSHOT, "ReadWritePaths").is_empty());
}

#[test]
fn both_have_no_network_no_shell_and_no_core_file() {
    for (name, unit) in [("snapshot", SNAPSHOT), ("mount", MOUNT)] {
        assert!(
            has(unit, "RestrictAddressFamilies=AF_NETLINK") && has(unit, "IPAddressDeny=any"),
            "{name}"
        );
        assert!(
            has(unit, "LimitCORE=0") && has(unit, "SystemCallArchitectures=native"),
            "{name}"
        );
        assert!(
            !unit.contains("/bin/sh") && !unit.contains("bash"),
            "{name}"
        );
        assert!(
            has(unit, "StandardInput=socket") && has(unit, "StandardOutput=socket"),
            "{name}"
        );
        let starts = lines_with(unit, "ExecStart=");
        assert_eq!(starts.len(), 1, "{name}");
    }
}

#[test]
fn each_socket_listens_where_the_code_connects_and_only_the_group_of_the_backups_may() {
    let p = Paths::system();
    for (socket, path) in [
        (SNAPSHOT_SOCKET, &p.zfs_snapshot_socket),
        (MOUNT_SOCKET, &p.zfs_mount_socket),
    ] {
        assert!(
            has(socket, &format!("ListenStream={}", path.display())),
            "{path:?}"
        );
        assert!(
            has(socket, &format!("SocketGroup={BACKUPS_CLASS_GROUP}")),
            "{path:?}"
        );
        assert!(
            has(socket, "SocketUser=root") && has(socket, "SocketMode=0660"),
            "{path:?}"
        );
        assert!(has(socket, "Accept=yes"), "{path:?}");
        assert!(
            !lines_with(socket, "MaxConnections=").is_empty(),
            "{path:?}"
        );
    }
    assert_ne!(p.zfs_snapshot_socket, p.zfs_mount_socket);
    assert!(
        [&p.snapshot_socket, &p.mount_socket]
            .iter()
            .all(|lvm| *lvm != &p.zfs_snapshot_socket && *lvm != &p.zfs_mount_socket)
    );
}

/// What a unit says, and not its comments: a comment may name what the unit is not.
fn directives(unit: &str) -> String {
    unit.lines()
        .filter(|l| !l.starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}
