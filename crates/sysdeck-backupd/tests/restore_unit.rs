//! The unit of the class that gives a restore to a person. What keeps it small is that it holds **one**
//! capability, to give files away, and not the one of the class that copies, and that it writes in a
//! folder that is only its own.

use std::path::Path;

use sysdeck_backup_capture::Paths;
use sysdeck_backup_wire::RESTORE_SOCKET;

const RESTORE: &str =
    include_str!("../../../packaging/systemd/sysdeck-backup-run-restore@.service.in");
const SOCKET: &str = include_str!("../../../packaging/systemd/sysdeck-backup-run-restore.socket");
const OTHERS: [(&str, &str); 7] = [
    (
        "backupd",
        include_str!("../../../packaging/systemd/sysdeck-backupd.service.in"),
    ),
    (
        "cycle",
        include_str!("../../../packaging/systemd/sysdeck-backup-cycle@.service.in"),
    ),
    (
        "snapshot",
        include_str!("../../../packaging/systemd/sysdeck-backup-run-snapshot@.service.in"),
    ),
    (
        "mount",
        include_str!("../../../packaging/systemd/sysdeck-backup-run-mount@.service.in"),
    ),
    (
        "capture",
        include_str!("../../../packaging/systemd/sysdeck-backup-run-capture@.service.in"),
    ),
    (
        "maintain",
        include_str!("../../../packaging/systemd/sysdeck-backup-maintain.service.in"),
    ),
    (
        "scheduled",
        include_str!("../../../packaging/systemd/sysdeck-backup-scheduled.service.in"),
    ),
];
const MAKEFILE: &str = include_str!("../../../packaging/Makefile");

fn has(unit: &str, line: &str) -> bool {
    unit.lines().any(|l| l == line)
}

fn lines_with<'a>(unit: &'a str, start: &str) -> Vec<&'a str> {
    unit.lines().filter(|l| l.starts_with(start)).collect()
}

#[test]
fn the_class_holds_one_capability_which_gives_files_away_and_not_the_one_of_the_class_that_copies()
{
    assert!(has(RESTORE, "User=sysdeck-backup-capture"));
    assert!(has(RESTORE, "CapabilityBoundingSet=CAP_CHOWN"));
    assert!(has(RESTORE, "AmbientCapabilities=CAP_CHOWN"));
    assert_eq!(RESTORE.matches("CAP_").count(), 2, "no other capability");
    assert!(has(RESTORE, "NoNewPrivileges=true") && !RESTORE.contains("User=root"));
    for (name, unit) in OTHERS {
        assert!(
            !unit.contains("CAP_CHOWN"),
            "{name}: nobody else gives files away"
        );
    }
    let capture = OTHERS.iter().find(|(n, _)| *n == "capture").unwrap().1;
    assert!(capture.contains("CAP_DAC_READ_SEARCH") && !RESTORE.contains("CAP_DAC_READ_SEARCH"));
}

#[test]
fn the_calls_that_give_a_file_are_given_back_after_the_group_that_holds_them_is_taken_away() {
    let filters = lines_with(RESTORE, "SystemCallFilter=");
    assert_eq!(
        filters,
        [
            "SystemCallFilter=@system-service",
            "SystemCallFilter=~@privileged @resources",
            "SystemCallFilter=@chown"
        ],
        "the lines are read in order: what the last gives back is only the calls that give a file"
    );
    assert!(
        has(RESTORE, "SystemCallArchitectures=native")
            && has(RESTORE, "MemoryDenyWriteExecute=true")
    );
}

#[test]
fn it_writes_only_its_own_folder_and_the_repository_where_the_lock_of_a_reader_is_kept() {
    let root = Paths::system(Path::new("/credentials")).restore_root;
    let name = root.file_name().unwrap().to_str().unwrap();
    assert_eq!(root.parent(), Some(Path::new("/var/lib")));
    assert_eq!(
        lines_with(RESTORE, "StateDirectory="),
        [format!("StateDirectory={name}")]
    );
    assert_eq!(
        lines_with(RESTORE, "StateDirectoryMode="),
        ["StateDirectoryMode=0711"]
    );
    assert_eq!(
        lines_with(RESTORE, "ReadWritePaths="),
        ["ReadWritePaths=@REPOSITORY@"]
    );
    assert!(has(RESTORE, "ProtectSystem=strict") && has(RESTORE, "ProtectHome=true"));
    assert!(
        !RESTORE.contains("BindReadOnlyPaths"),
        "it never sees a snapshot that is mounted"
    );
    for (other, unit) in OTHERS {
        assert!(
            !unit.contains(&format!("StateDirectory={name}")),
            "{other}: the folder is only this class's"
        );
        assert!(
            lines_with(unit, "StateDirectory=")
                .iter()
                .all(|l| !l.contains("restore")),
            "{other}"
        );
    }
}

#[test]
fn it_has_no_network_a_key_that_only_it_sees_and_a_time_to_end_in() {
    assert!(has(RESTORE, "PrivateNetwork=true") && has(RESTORE, "RestrictAddressFamilies=AF_UNIX"));
    assert!(has(RESTORE, "IPAddressDeny=any"));
    assert!(has(
        RESTORE,
        "LoadCredentialEncrypted=repokey:/etc/sysdeck/backup-repository-key.cred"
    ));
    let limit: u64 = lines_with(RESTORE, "RuntimeMaxSec=")[0]
        .trim_start_matches("RuntimeMaxSec=")
        .parse()
        .unwrap();
    assert!((3600..=86_400).contains(&limit), "{limit}");
    assert!(has(
        RESTORE,
        "ExecStart=@LIBEXECDIR@/sysdeck-backup-restorer"
    ));
}

#[test]
fn the_socket_is_where_the_code_connects_and_only_the_group_of_the_service_may() {
    assert!(has(SOCKET, &format!("ListenStream={RESTORE_SOCKET}")));
    assert!(has(SOCKET, "SocketGroup=sysdeck-backupd") && has(SOCKET, "SocketMode=0660"));
    assert!(has(SOCKET, "SocketUser=root") && has(SOCKET, "Accept=yes"));
    assert!(
        has(SOCKET, "MaxConnections=4"),
        "two restores and two connections for the lists"
    );
}

#[test]
fn the_package_installs_the_class_with_the_others() {
    assert!(MAKEFILE.contains("BACKUP_CLASSES = snapshot mount capture restore"));
    assert!(
        MAKEFILE
            .contains("sysdeck-backup-restorer $(DESTDIR)$(LIBEXECDIR)/sysdeck-backup-restorer")
    );
    assert!(
        MAKEFILE.matches("sysdeck-backup-restorer").count() >= 3,
        "installed and taken away"
    );
}

#[test]
fn the_service_waits_for_a_restore_as_long_as_the_unit_lets_it_and_five_minutes_more() {
    use sysdeck_backupd::restores::{LIST_WAIT, RESTORE_WAIT};
    let unit: u64 = lines_with(RESTORE, "RuntimeMaxSec=")[0]
        .trim_start_matches("RuntimeMaxSec=")
        .parse()
        .unwrap();
    assert_eq!(RESTORE_WAIT.as_secs(), unit + 300);
    assert_eq!(LIST_WAIT.as_secs(), 30);
}
