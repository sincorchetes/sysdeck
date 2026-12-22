//! The line of the maintenance that the service makes (`sysdeck_backupd::calendar::maintenance_line`) from real
//! records, and what the panel reads of it: the same state, the same time, the same words. A change of the
//! format on either side breaks here.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::time::{Duration, UNIX_EPOCH};

use sysdeck_backup_state::{How, Maintained, STALE_AFTER, Verdict as Said, write_maintained};
use sysdeck_backupd::{calendar::maintenance_line, summary::MaintenanceFiles};
use sysdeck_backups::{MaintenanceState, Verdict, parse_status};
use sysdeck_testutil::TempDir;

const NOW: u64 = 1_800_000_000;

fn read(dir: &TempDir) -> sysdeck_backups::Maintenance {
    let (left, pinned) = (dir.path().join("maintained"), dir.path().join("pin"));
    let line = maintenance_line(
        &MaintenanceFiles {
            left: &left,
            pinned: &pinned,
        },
        NOW,
    );
    let report = parse_status(std::slice::from_ref(&line));
    assert_eq!(report.ignored, 0, "the panel did not understand: {line}");
    report.maintenance.unwrap()
}

fn left(dir: &TempDir, how: How, ago: u64, check: Said, restore: Said) {
    write_maintained(
        &dir.path().join("maintained"),
        &Maintained {
            at: NOW - ago,
            how,
            check,
            restore,
        },
    )
    .unwrap();
}

#[test]
fn the_panel_reads_each_state_that_the_service_says_with_its_time_and_its_words() {
    let dir = TempDir::new("contract-maintenance");
    assert_eq!(read(&dir).state, MaintenanceState::None);
    left(&dir, How::Well, 100, Said::Ok, Said::Ok);
    let ok = read(&dir);
    assert_eq!(
        (ok.state, ok.at, ok.check, ok.restore),
        (
            MaintenanceState::Ok,
            Some(NOW - 100),
            Verdict::Ok,
            Verdict::Ok
        )
    );
    left(&dir, How::Attention, 50, Said::Failed, Said::NotRun);
    let failed = read(&dir);
    assert_eq!(
        (failed.state, failed.at, failed.check, failed.restore),
        (
            MaintenanceState::Failed,
            Some(NOW - 50),
            Verdict::Failed,
            Verdict::NotRun
        )
    );
    left(&dir, How::Interrupted, 10, Said::NotRun, Said::NotRun);
    assert_eq!(read(&dir).state, MaintenanceState::Interrupted);
    left(&dir, How::Well, STALE_AFTER + 1, Said::Ok, Said::Ok);
    assert_eq!(read(&dir).state, MaintenanceState::Stale);
    fs::write(dir.path().join("maintained"), "not a record\n").unwrap();
    let unreadable = read(&dir);
    assert_eq!(unreadable.state, MaintenanceState::Unreadable);
    assert_eq!(unreadable.at, None);
}

#[test]
fn a_maintenance_that_never_ran_is_stale_from_the_pin_and_the_panel_reads_it_with_no_time() {
    let dir = TempDir::new("contract-maintenance-pin");
    let pin = dir.path().join("pin");
    fs::write(&pin, "a".repeat(64)).unwrap();
    fs::File::options()
        .write(true)
        .open(&pin)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(NOW - STALE_AFTER - 60))
        .unwrap();
    let stale = read(&dir);
    assert_eq!(
        (stale.state, stale.at, stale.check, stale.restore),
        (
            MaintenanceState::Stale,
            None,
            Verdict::NotRun,
            Verdict::NotRun
        )
    );
}
