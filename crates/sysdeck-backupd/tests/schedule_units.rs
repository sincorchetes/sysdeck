//! The units of the calendar: what they hold, what they wait for and where they agree with the code.

use sysdeck_backup_cycle::Paths;
use sysdeck_backup_schedule::{CAPTURE_SOCKET, PROFILE_FILE};
use sysdeck_core::backups::BACKUPS_RUNS_USER;

const SCHEDULED: &str =
    include_str!("../../../packaging/systemd/sysdeck-backup-scheduled.service.in");
const SCHEDULED_TIMER: &str =
    include_str!("../../../packaging/systemd/sysdeck-backup-scheduled.timer");
const MAINTAIN_TIMER: &str =
    include_str!("../../../packaging/systemd/sysdeck-backup-maintain.timer");
const CAPTURE_SOCKET_UNIT: &str =
    include_str!("../../../packaging/systemd/sysdeck-backup-run-capture.socket");
const OTHERS: [(&str, &str); 6] = [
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
];

fn has(unit: &str, line: &str) -> bool {
    unit.lines().any(|l| l == line)
}

fn lines_with<'a>(unit: &'a str, start: &str) -> Vec<&'a str> {
    unit.lines().filter(|l| l.starts_with(start)).collect()
}

#[test]
fn the_calendar_asks_the_sockets_and_holds_no_capability_and_writes_only_its_records() {
    assert!(has(SCHEDULED, &format!("User={BACKUPS_RUNS_USER}")));
    assert!(has(SCHEDULED, "CapabilityBoundingSet=") && !SCHEDULED.contains("CAP_"));
    assert!(has(SCHEDULED, "NoNewPrivileges=true") && has(SCHEDULED, "ProtectSystem=strict"));
    assert!(
        has(SCHEDULED, "PrivateNetwork=true") && has(SCHEDULED, "RestrictAddressFamilies=AF_UNIX")
    );
    assert!(
        lines_with(SCHEDULED, "ReadWritePaths").is_empty(),
        "only its StateDirectory"
    );
    let history = Paths::system().history;
    let name = history.file_name().unwrap().to_str().unwrap();
    assert_eq!(
        lines_with(SCHEDULED, "StateDirectory="),
        [format!("StateDirectory={name}")]
    );
    assert!(has(SCHEDULED, "Type=oneshot"));
    assert!(has(
        SCHEDULED,
        "ExecStart=@LIBEXECDIR@/sysdeck-backup-schedule"
    ));
    assert!(has(SCHEDULED, "MemoryDenyWriteExecute=true"));
    assert!(has(SCHEDULED, "SystemCallFilter=~@privileged @resources"));
}

#[test]
fn only_the_calendar_waits_for_the_cable_and_only_it_starts_after_the_two_sockets() {
    assert!(has(SCHEDULED, "ConditionACPower=true"));
    for (name, unit) in OTHERS {
        assert!(
            !unit.contains("ConditionACPower"),
            "{name}: a copy that began is not stopped"
        );
    }
    for timer in [SCHEDULED_TIMER, MAINTAIN_TIMER] {
        assert!(
            !timer.contains("Condition"),
            "the condition is of the service"
        );
    }
    let sockets = "sysdeck-backup-cycle.socket sysdeck-backup-run-capture.socket";
    assert!(has(SCHEDULED, &format!("After={sockets}")));
    assert!(has(SCHEDULED, &format!("Wants={sockets}")));
}

#[test]
fn the_sockets_it_asks_are_where_the_units_listen() {
    assert!(has(
        CAPTURE_SOCKET_UNIT,
        &format!("ListenStream={CAPTURE_SOCKET}")
    ));
    assert_eq!(PROFILE_FILE, "/etc/sysdeck/backup-schedule");
    let cycle = include_str!("../../../packaging/systemd/sysdeck-backup-cycle.socket");
    assert!(has(
        cycle,
        &format!("ListenStream={}", Paths::system().cycle_socket.display())
    ));
}

#[test]
fn the_calendar_looks_every_hour_and_the_maintenance_every_week_and_both_catch_up() {
    assert!(has(SCHEDULED_TIMER, "OnCalendar=hourly"));
    assert!(has(MAINTAIN_TIMER, "OnCalendar=weekly"));
    for timer in [SCHEDULED_TIMER, MAINTAIN_TIMER] {
        assert!(has(timer, "Persistent=true"));
        assert_eq!(
            lines_with(timer, "RandomizedDelaySec=").len(),
            1,
            "so that machines do not all start together"
        );
        assert!(has(timer, "WantedBy=timers.target"));
        assert!(
            lines_with(timer, "Unit=").is_empty(),
            "each starts the service of its name"
        );
    }
}
