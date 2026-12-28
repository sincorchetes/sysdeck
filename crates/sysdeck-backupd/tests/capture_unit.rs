//! The unit of the class that copies a snapshot. It is the one program of the backups that reads
//! files that somebody else wrote, and the test is what keeps it small: its own user, one
//! capability that only reads, no network, one folder to write, and a time to end in that is
//! shorter than the run's.

use sysdeck_backup_cycle::Paths;

const CAPTURE: &str =
    include_str!("../../../packaging/systemd/sysdeck-backup-run-capture@.service.in");
const SOCKET: &str = include_str!("../../../packaging/systemd/sysdeck-backup-run-capture.socket");
const CYCLE: &str = include_str!("../../../packaging/systemd/sysdeck-backup-cycle@.service.in");
const SYSUSERS: &str = include_str!("../../../packaging/sysusers.conf");
const MAKEFILE: &str = include_str!("../../../packaging/Makefile");

fn has(unit: &str, line: &str) -> bool {
    unit.lines().any(|l| l == line)
}

fn lines_with<'a>(unit: &'a str, start: &str) -> Vec<&'a str> {
    unit.lines().filter(|l| l.starts_with(start)).collect()
}

fn seconds(unit: &str) -> u64 {
    let line = lines_with(unit, "RuntimeMaxSec=");
    assert_eq!(line.len(), 1);
    line[0]
        .trim_start_matches("RuntimeMaxSec=")
        .parse()
        .unwrap()
}

#[test]
fn the_class_has_its_own_user_and_the_one_capability_that_only_reads() {
    assert!(has(CAPTURE, "User=sysdeck-backup-capture"));
    assert!(has(CAPTURE, "CapabilityBoundingSet=CAP_DAC_READ_SEARCH"));
    assert!(has(CAPTURE, "AmbientCapabilities=CAP_DAC_READ_SEARCH"));
    assert_eq!(CAPTURE.matches("CAP_").count(), 2, "no other capability");
    assert!(!CAPTURE.contains("User=root") && has(CAPTURE, "NoNewPrivileges=true"));
    assert!(
        SYSUSERS
            .lines()
            .any(|l| l.starts_with("u sysdeck-backup-capture ")),
        "the user exists in the package"
    );
    assert!(
        !SYSUSERS.contains("u sysdeck-backup-capture sysdeck-backup"),
        "and it is not the user of the run: nobody else reads its memory"
    );
}

#[test]
fn it_can_write_only_the_repository_and_read_the_mounts_through_their_parent() {
    assert_eq!(
        lines_with(CAPTURE, "ReadWritePaths="),
        ["ReadWritePaths=@REPOSITORY@"]
    );
    let mounts = Paths::system().mount_root;
    assert_eq!(
        lines_with(CAPTURE, "BindReadOnlyPaths="),
        [format!("BindReadOnlyPaths={}", mounts.display())],
        "the parent: a bind of one mount point keeps a copy of it and blocks the removal"
    );
    assert!(has(CAPTURE, "ProtectSystem=strict") && has(CAPTURE, "ProtectHome=true"));
    for sandbox in [
        "PrivateTmp=true",
        "PrivateDevices=true",
        "ProtectProc=invisible",
        "RestrictNamespaces=true",
        "MemoryDenyWriteExecute=true",
        "LockPersonality=true",
        "RestrictSUIDSGID=true",
        "SystemCallArchitectures=native",
    ] {
        assert!(has(CAPTURE, sandbox), "{sandbox}");
    }
    assert!(!CAPTURE.contains("DeviceAllow") && !CAPTURE.contains("DevicePolicy"));
}

#[test]
fn it_reaches_nothing_but_its_socket_and_gets_its_key_as_a_credential() {
    assert!(has(CAPTURE, "PrivateNetwork=true"));
    assert!(has(CAPTURE, "RestrictAddressFamilies=AF_UNIX"));
    assert!(has(CAPTURE, "IPAddressDeny=any"));
    let key = Paths::system()
        .volumes
        .with_file_name("backup-repository-key.cred");
    assert_eq!(
        lines_with(CAPTURE, "LoadCredentialEncrypted="),
        [format!("LoadCredentialEncrypted=repokey:{}", key.display())],
        "the name that the program reads is `repokey`"
    );
    assert!(has(
        CAPTURE,
        "ExecStart=@LIBEXECDIR@/sysdeck-backup-capture"
    ));
    assert!(
        has(CAPTURE, "StandardInput=socket") && has(CAPTURE, "StandardOutput=socket"),
        "one connection, given by the socket"
    );
    assert!(!CAPTURE.contains("/bin/sh") && !CAPTURE.contains("bash"));
}

#[test]
fn it_gives_way_to_everything_else_and_ends_before_the_run_does() {
    assert!(has(CAPTURE, "Nice=19") && has(CAPTURE, "IOSchedulingClass=idle"));
    assert!(has(CAPTURE, "CPUWeight=10"));
    assert!(
        seconds(CAPTURE) < seconds(CYCLE),
        "the run hears how the copy ended and gives the snapshot back"
    );
    assert!(
        seconds(CYCLE) - seconds(CAPTURE) >= 1800,
        "with time to clean up"
    );
    assert!(seconds(CAPTURE) >= 3600);
}

#[test]
fn the_socket_is_the_runs_and_only_one_copy_at_a_time_may_be_waiting_for_the_next() {
    assert!(has(SOCKET, "ListenStream=/run/sysdeck-backup-capture.sock"));
    assert!(has(SOCKET, "SocketUser=root") && has(SOCKET, "SocketGroup=sysdeck-backup-class"));
    assert!(has(SOCKET, "SocketMode=0660") && has(SOCKET, "Accept=yes"));
    assert_eq!(lines_with(SOCKET, "MaxConnections=").len(), 1);
}

#[test]
fn the_makefile_installs_the_class_and_the_tool_and_a_run_copies_only_when_told_to() {
    assert!(MAKEFILE.contains("BACKUP_CLASSES = snapshot mount capture"));
    assert!(
        MAKEFILE.contains("sysdeck-backup-capture $(DESTDIR)$(LIBEXECDIR)/sysdeck-backup-capture")
    );
    assert!(
        MAKEFILE.contains("sysdeck-backup-custody $(DESTDIR)$(LIBEXECDIR)/sysdeck-backup-custody")
    );
    assert!(
        MAKEFILE.lines().any(|l| l.trim() == "CAPTURE    ?="),
        "a trial by default"
    );
    assert!(MAKEFILE.contains("-e 's|@CAPTURE@|$(CAPTURE)|g'"));
    assert!(MAKEFILE.contains("-e 's|@REPOSITORY@|$(REPOSITORY)|g'"));
}
