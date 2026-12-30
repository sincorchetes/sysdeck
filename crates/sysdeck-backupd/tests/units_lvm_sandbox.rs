//! What the class that makes snapshots of LVM may write, as it was measured
//! (`nix/tests/backups-sandbox.nix`, section 8): the three folders of LVM and nothing else of
//! root's. A line that opens more, or one of the options that were seen to open `/run` again,
//! fails here.

const SNAPSHOT: &str =
    include_str!("../../../packaging/systemd/sysdeck-backup-run-snapshot@.service.in");
const TMPFILES: &str = include_str!("../../../packaging/tmpfiles.conf");
const MODULE: &str = include_str!("../../../nix/backups-module.nix");

/// The folders that LVM writes when it makes or removes a snapshot.
const WRITABLE: [&str; 3] = ["/run/lock/lvm", "/etc/lvm/archive", "/etc/lvm/backup"];

fn has(unit: &str, line: &str) -> bool {
    unit.lines().any(|l| l == line)
}

/// What every line of the unit with this key lists, in order.
fn listed<'a>(unit: &'a str, key: &str) -> Vec<&'a str> {
    unit.lines()
        .filter_map(|l| l.strip_prefix(key)?.strip_prefix('='))
        .flat_map(str::split_whitespace)
        .collect()
}

#[test]
fn the_class_writes_the_three_folders_of_lvm_and_nothing_else_of_roots() {
    assert!(has(SNAPSHOT, "ProtectSystem=strict"));
    assert_eq!(listed(SNAPSHOT, "ReadWritePaths"), WRITABLE);
    for key in ["BindPaths", "StateDirectory", "RuntimeDirectory"] {
        assert!(listed(SNAPSHOT, key).is_empty(), "{key} is writable too");
    }
    assert!(has(SNAPSHOT, "ProtectHome=true") && has(SNAPSHOT, "PrivateTmp=true"));
}

#[test]
fn what_protect_system_leaves_open_is_closed_by_name() {
    assert_eq!(
        listed(SNAPSHOT, "ReadOnlyPaths"),
        ["/run", "/dev", "/sys", "/proc/sys", "-/proc/sysrq-trigger"]
    );
    for line in [
        "ProtectKernelModules=true",
        "ProtectKernelLogs=true",
        "RestrictNamespaces=true",
    ] {
        assert!(has(SNAPSHOT, line), "{line}");
    }
}

#[test]
fn neither_systemd_nor_the_system_bus_can_be_reached_from_the_class() {
    assert!(has(SNAPSHOT, "TemporaryFileSystem=/run/systemd:ro"));
    assert!(has(SNAPSHOT, "InaccessiblePaths=-/run/dbus"));
    assert!(has(SNAPSHOT, "IPAddressDeny=any"));
}

#[test]
fn no_option_that_was_seen_to_open_run_again_or_to_break_lvm_is_in_the_unit() {
    // Measured on systemd 262: each of the first four mounts the API file systems again, and
    // `/run` and `/dev` are then writable whatever the lines above say. With `PrivateDevices=`
    // the volume group is not found.
    for option in [
        "ProtectKernelTunables",
        "ProtectControlGroups",
        "ProtectProc",
        "MountAPIVFS",
        "ProcSubset",
        "PrivateDevices",
    ] {
        let set = SNAPSHOT
            .lines()
            .any(|l| l.starts_with(&format!("{option}=")));
        assert!(!set, "{option} in the unit that runs LVM");
    }
}

#[test]
fn the_folders_it_may_write_are_made_where_the_unit_is_installed() {
    // A folder of `ReadWritePaths=` that is not there stops the unit (it has no `-`), so both
    // the packages and the module for NixOS make the three, as LVM makes them.
    for folder in WRITABLE {
        assert!(!folder.starts_with('-'));
        let rule = format!("d {folder} 0700 root root -");
        let fields = |line: &str| {
            line.split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        assert!(
            TMPFILES.lines().any(|l| fields(l) == fields(&rule)),
            "packaging/tmpfiles.conf: {rule}"
        );
        assert!(
            MODULE.contains(&format!("\"{rule}\"")),
            "nix/backups-module.nix: {rule}"
        );
    }
}
