//! What the units, the polkit file, the packaging files and the code say must not drift apart.
//! The point of the classes is that each holds only what its job needs, and what was measured
//! (`nix/tests/backups-sandbox.nix`) is what these tests keep: a unit that takes a capability, a
//! device or a namespace it should not, or loses one it needs, fails here.

use std::collections::BTreeSet;

use sysdeck_backup_cycle::Paths;
use sysdeck_core::backups::{BACKUPS_NAME, BACKUPS_USER};

const SERVICE: &str = include_str!("../../../packaging/systemd/sysdeck-backupd.service.in");
const CYCLE: &str = include_str!("../../../packaging/systemd/sysdeck-backup-cycle@.service.in");
const CYCLE_SOCKET: &str = include_str!("../../../packaging/systemd/sysdeck-backup-cycle.socket");
const SNAPSHOT: &str =
    include_str!("../../../packaging/systemd/sysdeck-backup-run-snapshot@.service.in");
const SNAPSHOT_SOCKET: &str =
    include_str!("../../../packaging/systemd/sysdeck-backup-run-snapshot.socket");
const MOUNT: &str = include_str!("../../../packaging/systemd/sysdeck-backup-run-mount@.service.in");
const MOUNT_SOCKET: &str =
    include_str!("../../../packaging/systemd/sysdeck-backup-run-mount.socket");

fn has(unit: &str, line: &str) -> bool {
    unit.lines().any(|l| l == line)
}

fn lines_with<'a>(unit: &'a str, start: &str) -> Vec<&'a str> {
    unit.lines().filter(|l| l.starts_with(start)).collect()
}

fn paths() -> Paths {
    Paths::system()
}

fn show(path: &std::path::Path) -> String {
    path.display().to_string()
}

#[test]
fn the_service_holds_no_privilege_and_writes_only_where_the_runs_keep_their_journals() {
    assert!(has(SERVICE, "CapabilityBoundingSet="));
    assert!(!SERVICE.contains("CAP_"));
    assert!(has(SERVICE, &format!("User={BACKUPS_USER}")));
    assert!(has(SERVICE, &format!("BusName={BACKUPS_NAME}")));
    assert!(has(SERVICE, "PrivateNetwork=true") && has(SERVICE, "RestrictAddressFamilies=AF_UNIX"));
    assert_eq!(
        lines_with(SERVICE, "ReadWritePaths"),
        [format!("ReadWritePaths={}", show(&paths().state_dir))]
    );
    assert!(has(SERVICE, "Requires=sysdeck-backup-cycle.socket"));
    for socket in [
        "sysdeck-backup-cycle.socket",
        "sysdeck-backup-run-snapshot.socket",
        "sysdeck-backup-run-mount.socket",
    ] {
        let after = lines_with(SERVICE, "After=")[0];
        assert!(after.contains(socket), "{socket}");
    }
}

#[test]
fn each_socket_listens_where_the_code_connects_and_only_the_group_of_the_backups_may() {
    let p = paths();
    for (socket, path) in [
        (CYCLE_SOCKET, &p.cycle_socket),
        (SNAPSHOT_SOCKET, &p.snapshot_socket),
        (MOUNT_SOCKET, &p.mount_socket),
    ] {
        assert!(
            has(socket, &format!("ListenStream={}", show(path))),
            "{path:?}"
        );
        assert!(
            has(socket, &format!("SocketGroup={BACKUPS_USER}")),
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
}

#[test]
fn a_run_has_no_capability_sweeps_whenever_it_ends_and_has_a_time_to_end_in() {
    assert!(has(CYCLE, "CapabilityBoundingSet="));
    assert!(!CYCLE.contains("CAP_"));
    assert!(has(CYCLE, &format!("User={BACKUPS_USER}")));
    assert!(has(
        CYCLE,
        "ExecStart=@LIBEXECDIR@/sysdeck-backup-cycle @CAPTURE@"
    ));
    assert!(has(
        CYCLE,
        "ExecStopPost=@LIBEXECDIR@/sysdeck-backup-cycle sweep"
    ));
    assert!(has(CYCLE, "StandardInput=socket") && has(CYCLE, "StandardOutput=socket"));
    let limit = lines_with(CYCLE, "RuntimeMaxSec=");
    assert_eq!(limit.len(), 1);
    let seconds: u64 = limit[0]
        .trim_start_matches("RuntimeMaxSec=")
        .parse()
        .unwrap();
    assert!((60..=86_400).contains(&seconds), "{seconds}");
    assert_eq!(
        lines_with(CYCLE, "ReadWritePaths"),
        [format!("ReadWritePaths={}", show(&paths().state_dir))]
    );
    assert!(has(CYCLE, "PrivateNetwork=true") && has(CYCLE, "RestrictAddressFamilies=AF_UNIX"));
    assert!(has(CYCLE, "Nice=19") && has(CYCLE, "IOSchedulingClass=idle"));
}

#[test]
fn only_the_two_classes_hold_a_capability_and_it_is_the_same_one() {
    for (name, unit) in [("snapshot", SNAPSHOT), ("mount", MOUNT)] {
        assert!(has(unit, "CapabilityBoundingSet=CAP_SYS_ADMIN"), "{name}");
        assert_eq!(
            unit.matches("CAP_").count(),
            1,
            "{name}: no other capability"
        );
        assert!(
            has(unit, "User=root") && has(unit, "NoNewPrivileges=true"),
            "{name}"
        );
        assert!(!unit.contains("AmbientCapabilities"), "{name}");
    }
    for (name, unit) in [("service", SERVICE), ("run", CYCLE)] {
        assert!(
            !unit.contains("User=root") && !unit.contains("CAP_"),
            "{name}"
        );
    }
}

#[test]
fn each_class_runs_its_own_class_and_only_the_one_that_makes_snapshots_is_given_the_list() {
    let p = paths();
    let start = |unit: &str| {
        lines_with(unit, "ExecStart=")
            .into_iter()
            .next()
            .unwrap()
            .to_owned()
    };
    let snapshot = start(SNAPSHOT);
    let mount = start(MOUNT);
    assert!(
        snapshot.starts_with("ExecStart=@LIBEXECDIR@/sysdeck-backup-run snapshot "),
        "{snapshot}"
    );
    assert!(
        mount.starts_with("ExecStart=@LIBEXECDIR@/sysdeck-backup-run mount "),
        "{mount}"
    );
    assert!(
        snapshot.ends_with(&format!("--volumes {}", show(&p.volumes))),
        "{snapshot}"
    );
    assert!(
        !mount.contains("--volumes"),
        "the class that mounts has no say in what is copied"
    );
    assert!(
        mount.ends_with(&format!("--mount-root {}", show(&p.mount_root))),
        "{mount}"
    );
    for line in [&snapshot, &mount] {
        assert!(line.contains("--bin-dir @TOOLDIR@"), "{line}");
    }
}

#[test]
fn the_devices_are_closed_and_both_classes_have_the_same_list_without_a_wildcard() {
    let allowed = |unit: &str| -> BTreeSet<String> {
        lines_with(unit, "DeviceAllow=")
            .into_iter()
            .map(str::to_owned)
            .collect()
    };
    assert!(has(SNAPSHOT, "DevicePolicy=closed") && has(MOUNT, "DevicePolicy=closed"));
    assert_eq!(
        allowed(SNAPSHOT),
        allowed(MOUNT),
        "the mount class reads the volume to check it, as the other does"
    );
    let list = allowed(SNAPSHOT);
    for needed in [
        "DeviceAllow=/dev/mapper/control rw",
        "DeviceAllow=block-device-mapper rw",
    ] {
        assert!(list.contains(needed), "{needed}");
    }
    assert!(
        list.iter()
            .all(|l| l.ends_with(" rw") && !l.contains('*') && !l.starts_with("DeviceAllow=char")),
        "{list:?}"
    );
    for unit in [SERVICE, CYCLE] {
        assert!(has(unit, "PrivateDevices=true") && !unit.contains("DeviceAllow"));
    }
}

#[test]
fn the_class_that_mounts_has_no_namespace_that_the_mount_would_vanish_in() {
    // Measured: a mount made by a unit with a mount namespace does not reach the host, not even
    // with `MountFlags=shared`. Each of these makes one (or is not measured with the mounts).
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
fn what_broke_lvm_when_measured_is_in_no_class() {
    for (name, unit) in [("snapshot", SNAPSHOT), ("mount", MOUNT)] {
        assert!(
            lines_with(unit, "PrivateIPC=").is_empty(),
            "{name}: it waits for a semaphore that udev signals from the host"
        );
        assert!(
            has(unit, "RestrictAddressFamilies=AF_UNIX") && has(unit, "IPAddressDeny=any"),
            "{name}"
        );
        assert!(
            has(unit, "LimitCORE=0") && has(unit, "SystemCallArchitectures=native"),
            "{name}"
        );
        assert!(
            has(unit, "SystemCallFilter=@system-service")
                || has(unit, "SystemCallFilter=@system-service @mount"),
            "{name}"
        );
        assert!(
            lines_with(unit, "RuntimeMaxSec=").len() == 1,
            "{name}: nothing here takes longer than two minutes"
        );
    }
}

#[test]
fn every_unit_runs_a_program_of_the_folder_of_the_programs_and_nothing_else() {
    for (name, unit) in [
        ("service", SERVICE),
        ("cycle", CYCLE),
        ("snapshot", SNAPSHOT),
        ("mount", MOUNT),
    ] {
        let starts = lines_with(unit, "ExecStart=");
        assert_eq!(starts.len(), 1, "{name}");
        assert!(
            starts[0].starts_with("ExecStart=@LIBEXECDIR@/sysdeck-backup"),
            "{name}: {}",
            starts[0]
        );
        assert!(
            !unit.contains("/bin/sh") && !unit.contains("bash"),
            "{name}: no shell"
        );
    }
}
