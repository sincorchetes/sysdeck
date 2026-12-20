//! Where the records of the calendar are kept, and who may write them.

use sysdeck_backup_cycle::Paths;

const CYCLE: &str = include_str!("../../../packaging/systemd/sysdeck-backup-cycle@.service.in");
const CAPTURE: &str =
    include_str!("../../../packaging/systemd/sysdeck-backup-run-capture@.service.in");
const SNAPSHOT: &str =
    include_str!("../../../packaging/systemd/sysdeck-backup-run-snapshot@.service.in");
const MOUNT: &str = include_str!("../../../packaging/systemd/sysdeck-backup-run-mount@.service.in");

fn lines_with<'a>(unit: &'a str, start: &str) -> Vec<&'a str> {
    unit.lines().filter(|l| l.starts_with(start)).collect()
}

#[test]
fn the_run_keeps_its_records_in_the_folder_that_its_unit_makes_for_it_and_no_other_unit_writes_there()
 {
    let folder = Paths::system().history;
    assert_eq!(folder.parent().unwrap().to_str(), Some("/var/lib"));
    let name = folder.file_name().unwrap().to_str().unwrap();
    assert_eq!(
        lines_with(CYCLE, "StateDirectory="),
        [format!("StateDirectory={name}")]
    );
    for (what, unit) in [
        ("capture", CAPTURE),
        ("snapshot", SNAPSHOT),
        ("mount", MOUNT),
    ] {
        assert!(
            lines_with(unit, "StateDirectory=").is_empty()
                && !unit.contains("/var/lib/sysdeck-backup"),
            "the {what} class does not touch the records"
        );
    }
}

#[test]
fn the_service_of_the_bus_reads_the_records_and_cannot_write_them() {
    let service = include_str!("../../../packaging/systemd/sysdeck-backupd.service.in");
    assert!(lines_with(service, "ProtectSystem=strict").len() == 1);
    assert!(lines_with(service, "StateDirectory=").is_empty());
    assert!(
        lines_with(service, "ReadWritePaths")
            .iter()
            .all(|l| !l.contains("/var/lib")),
        "a folder it reads is read-only to it"
    );
}
