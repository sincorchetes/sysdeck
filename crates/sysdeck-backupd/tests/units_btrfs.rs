//! The two units of Btrfs and what makes them different from the others. **Neither has `/dev/btrfs-control`**
//! (measured in `nix/tests/backups-btrfs-edge.nix`: `btrfs` and `mount` do not open it for what the classes
//! do, and a file system of two disks is mounted without it): the unit that makes snapshots has no device
//! at all and a network namespace of its own, the one that mounts has the disks it opens and no namespace,
//! and nothing of Btrfs is in a unit of LVM or of ZFS nor the other way round. What these tests keep is
//! what was decided; the VM measures the rest.

use sysdeck_backup_cycle::Paths;
use sysdeck_core::backups::BACKUPS_CLASS_GROUP;

const SNAPSHOT: &str =
    include_str!("../../../packaging/systemd/sysdeck-backup-run-btrfs-snapshot@.service.in");
const SNAPSHOT_SOCKET: &str =
    include_str!("../../../packaging/systemd/sysdeck-backup-run-btrfs-snapshot.socket");
const MOUNT: &str =
    include_str!("../../../packaging/systemd/sysdeck-backup-run-btrfs-mount@.service.in");
const MOUNT_SOCKET: &str =
    include_str!("../../../packaging/systemd/sysdeck-backup-run-btrfs-mount.socket");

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
        "zfs snapshot",
        include_str!("../../../packaging/systemd/sysdeck-backup-run-zfs-snapshot@.service.in"),
    ),
    (
        "zfs mount",
        include_str!("../../../packaging/systemd/sysdeck-backup-run-zfs-mount@.service.in"),
    ),
    (
        "capture",
        include_str!("../../../packaging/systemd/sysdeck-backup-run-capture@.service.in"),
    ),
    (
        "restore",
        include_str!("../../../packaging/systemd/sysdeck-backup-run-restore@.service.in"),
    ),
];

fn has(unit: &str, line: &str) -> bool {
    unit.lines().any(|l| l == line)
}

fn lines_with<'a>(unit: &'a str, start: &str) -> Vec<&'a str> {
    unit.lines().filter(|l| l.starts_with(start)).collect()
}

#[test]
fn no_unit_has_the_control_device_of_btrfs_and_nothing_of_btrfs_is_in_a_unit_of_another_layer() {
    for (name, unit) in OTHERS {
        assert!(
            !directives(unit).to_lowercase().contains("btrfs"),
            "{name} has to do with Btrfs"
        );
    }
    for (name, unit) in [("snapshot", SNAPSHOT), ("mount", MOUNT)] {
        assert!(
            !directives(unit).contains("btrfs-control"),
            "{name} has the control device, which no command of the classes opens"
        );
        assert!(
            !directives(unit).to_lowercase().contains("zfs") && !unit.contains("/dev/mapper"),
            "{name} has to do with ZFS or LVM"
        );
    }
    assert!(has(MOUNT, "DevicePolicy=closed"));
}

#[test]
fn the_class_that_makes_snapshots_has_no_device_and_the_one_that_mounts_has_the_disks_it_opens() {
    assert!(has(SNAPSHOT, "DevicePolicy=closed") && has(SNAPSHOT, "PrivateDevices=false"));
    assert!(
        lines_with(SNAPSHOT, "DeviceAllow=").is_empty(),
        "no device at all, closed and not hidden: with no node `btrfs` counts the disks as missing"
    );
    let mounting = lines_with(MOUNT, "DeviceAllow=");
    assert!(
        !mounting.is_empty()
            && mounting.iter().all(|l| l.starts_with("DeviceAllow=block-")
                && l.ends_with(" rw")
                && !l.contains('*')),
        "{mounting:?}"
    );
}

#[test]
fn each_unit_of_btrfs_holds_the_one_capability_and_no_other() {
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
fn the_unit_outlives_the_longest_command_it_runs_and_does_not_live_for_ever() {
    let longest = sysdeck_backup_btrfs_run::Deadlines::STANDARD.slow.as_secs();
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
        snapshot.starts_with("ExecStart=@LIBEXECDIR@/sysdeck-backup-run-btrfs btrfs-snapshot "),
        "{snapshot}"
    );
    assert!(
        mount.starts_with("ExecStart=@LIBEXECDIR@/sysdeck-backup-run-btrfs btrfs-mount "),
        "{mount}"
    );
    assert!(
        snapshot.ends_with(&format!("--volumes {}", p.volumes.display())),
        "{snapshot}"
    );
    assert!(!mount.contains("--volumes"), "{mount}");
    for line in [&snapshot, &mount] {
        assert!(line.contains("--bin-dir @TOOLDIR@"), "{line}");
        assert!(
            line.contains(&format!("--mount-root {}", p.mount_root.display())),
            "{line}"
        );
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
fn the_class_that_makes_snapshots_is_sandboxed_and_writes_only_where_the_runs_mount() {
    for line in [
        "ProtectSystem=strict",
        "ProtectHome=true",
        "PrivateTmp=true",
        "PrivateNetwork=true",
        "TemporaryFileSystem=/run/systemd:ro",
        "RestrictNamespaces=true",
        "ProtectProc=invisible",
        "SystemCallFilter=~kill tkill tgkill rt_sigqueueinfo rt_tgsigqueueinfo pidfd_send_signal",
    ] {
        assert!(has(SNAPSHOT, line), "{line}");
    }
    assert_eq!(
        lines_with(SNAPSHOT, "ReadWritePaths"),
        [format!(
            "ReadWritePaths={}",
            Paths::system().mount_root.display()
        )]
    );
}

#[test]
fn both_have_no_network_no_shell_and_no_core_file() {
    for (name, unit) in [("snapshot", SNAPSHOT), ("mount", MOUNT)] {
        assert!(
            has(unit, "RestrictAddressFamilies=AF_UNIX") && has(unit, "IPAddressDeny=any"),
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
        assert_eq!(lines_with(unit, "ExecStart=").len(), 1, "{name}");
    }
}

#[test]
fn each_socket_listens_where_the_code_connects_and_only_the_group_of_the_backups_may() {
    let p = Paths::system();
    for (socket, path) in [
        (SNAPSHOT_SOCKET, &p.btrfs_snapshot_socket),
        (MOUNT_SOCKET, &p.btrfs_mount_socket),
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
    let all = [
        &p.snapshot_socket,
        &p.mount_socket,
        &p.zfs_snapshot_socket,
        &p.zfs_mount_socket,
        &p.btrfs_snapshot_socket,
        &p.btrfs_mount_socket,
    ];
    for (n, a) in all.iter().enumerate() {
        for b in &all[n + 1..] {
            assert_ne!(a, b, "two classes cannot share a socket");
        }
    }
}

/// What a unit says, and not its comments: a comment may name what the unit is not.
fn directives(unit: &str) -> String {
    unit.lines()
        .filter(|l| !l.starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}
