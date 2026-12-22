//! The unit of the round of maintenance: the user of the repository with no capability at all, the
//! one folder it writes, no mounts, and a time to end in.

use sysdeck_backup_cycle::Paths;

const MAINTAIN: &str =
    include_str!("../../../packaging/systemd/sysdeck-backup-maintain.service.in");
const CAPTURE: &str =
    include_str!("../../../packaging/systemd/sysdeck-backup-run-capture@.service.in");
const MAKEFILE: &str = include_str!("../../../packaging/Makefile");

fn has(unit: &str, line: &str) -> bool {
    unit.lines().any(|l| l == line)
}

fn lines_with<'a>(unit: &'a str, start: &str) -> Vec<&'a str> {
    unit.lines().filter(|l| l.starts_with(start)).collect()
}

#[test]
fn the_round_has_the_user_of_the_repository_and_no_capability_whatever() {
    assert!(has(MAINTAIN, "User=sysdeck-backup-capture"));
    assert!(has(MAINTAIN, "CapabilityBoundingSet="));
    assert!(!MAINTAIN.contains("CAP_") && !MAINTAIN.contains("AmbientCapabilities"));
    assert!(has(MAINTAIN, "NoNewPrivileges=true") && !MAINTAIN.contains("User=root"));
    assert!(
        CAPTURE.contains("CAP_DAC_READ_SEARCH"),
        "the class that copies is the one that has it"
    );
}

#[test]
fn it_writes_the_repository_sees_no_mounts_and_has_no_network() {
    assert_eq!(
        lines_with(MAINTAIN, "ReadWritePaths="),
        ["ReadWritePaths=@REPOSITORY@"]
    );
    assert!(
        lines_with(MAINTAIN, "BindReadOnlyPaths=").is_empty(),
        "it reads no snapshot"
    );
    // The one other place it writes: the record that the service of the backups reads, in a folder of
    // its own that the others can read and not write.
    assert_eq!(
        lines_with(MAINTAIN, "StateDirectory="),
        ["StateDirectory=sysdeck-backup-maintain"]
    );
    assert_eq!(
        lines_with(MAINTAIN, "StateDirectoryMode="),
        ["StateDirectoryMode=0755"]
    );
    assert!(lines_with(CAPTURE, "StateDirectory=").is_empty());
    assert!(!MAINTAIN.contains(&Paths::system().mount_root.display().to_string()));
    for line in [
        "ProtectSystem=strict",
        "ProtectHome=true",
        "PrivateTmp=true",
        "PrivateDevices=true",
        "ProtectProc=invisible",
        "PrivateNetwork=true",
        "RestrictAddressFamilies=AF_UNIX",
        "IPAddressDeny=any",
        "MemoryDenyWriteExecute=true",
        "SystemCallArchitectures=native",
        "SystemCallFilter=@system-service",
        "Nice=19",
        "IOSchedulingClass=idle",
    ] {
        assert!(has(MAINTAIN, line), "{line}");
    }
    let key = "LoadCredentialEncrypted=repokey:/etc/sysdeck/backup-repository-key.cred";
    for (name, unit) in [("round", MAINTAIN), ("copy", CAPTURE)] {
        assert!(
            lines_with(unit, "LoadCredential=").is_empty(),
            "{name}: a key in a plain file is never given"
        );
    }
    assert!(
        has(MAINTAIN, key) && has(CAPTURE, key),
        "the same credential, the same name"
    );
}

#[test]
fn it_is_one_round_that_ends_and_a_held_repository_is_not_a_failure() {
    assert!(has(MAINTAIN, "Type=oneshot"));
    assert!(has(
        MAINTAIN,
        "ExecStart=@LIBEXECDIR@/sysdeck-backup-maintain"
    ));
    assert!(
        has(MAINTAIN, "SuccessExitStatus=75"),
        "EX_TEMPFAIL, the code of the program"
    );
    let limit = lines_with(MAINTAIN, "RuntimeMaxSec=");
    assert_eq!(limit.len(), 1);
    let seconds: u64 = limit[0].split_once('=').unwrap().1.parse().unwrap();
    assert!((3600..=86_400).contains(&seconds), "{seconds}");
    assert!(!MAINTAIN.contains("/bin/sh") && !MAINTAIN.contains("bash"));
    assert!(MAKEFILE.contains("sysdeck-backup-maintain.service"));
    assert!(
        MAKEFILE
            .contains("sysdeck-backup-maintain $(DESTDIR)$(LIBEXECDIR)/sysdeck-backup-maintain")
    );
}

#[test]
fn the_two_units_that_open_the_repository_have_the_same_memory_guard_from_the_measure() {
    for (name, unit) in [("round", MAINTAIN), ("copy", CAPTURE)] {
        assert_eq!(lines_with(unit, "MemoryMax="), ["MemoryMax=2G"], "{name}");
        assert!(
            unit.contains("Measured"),
            "{name}: the number says where it comes from"
        );
    }
}
