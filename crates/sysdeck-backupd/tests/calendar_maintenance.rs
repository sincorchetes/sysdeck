//! The line that `Status` says of the maintenance: the same judgment as `Summary`, and a little more (when,
//! and what the check and the restore test said), in closed words and a time.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::time::{Duration, UNIX_EPOCH};

use sysdeck_backup_state::{How, Maintained, STALE_AFTER, Verdict, write_maintained};
use sysdeck_backupd::{
    calendar::maintenance_line,
    runs::{Local, Runs},
    summary::{MaintenanceFiles, maintenance_of},
};
use sysdeck_testutil::TempDir;

const NOW: u64 = 1_800_000_000;

struct Place {
    dir: TempDir,
}

impl Place {
    fn new() -> Self {
        Self {
            dir: TempDir::new("calendar-maintenance"),
        }
    }

    fn left(&self, how: How, ago: u64, check: Verdict, restore: Verdict) {
        write_maintained(
            &self.dir.path().join("maintained"),
            &Maintained {
                at: NOW - ago,
                how,
                check,
                restore,
            },
        )
        .unwrap();
    }

    fn pinned_ago(&self, ago: u64) {
        let pin = self.dir.path().join("pin");
        fs::write(&pin, "a".repeat(64)).unwrap();
        fs::File::options()
            .write(true)
            .open(&pin)
            .unwrap()
            .set_modified(UNIX_EPOCH + Duration::from_secs(NOW - ago))
            .unwrap();
    }

    fn line(&self) -> String {
        let (left, pinned) = (
            self.dir.path().join("maintained"),
            self.dir.path().join("pin"),
        );
        maintenance_line(
            &MaintenanceFiles {
                left: &left,
                pinned: &pinned,
            },
            NOW,
        )
    }
}

#[test]
fn each_state_is_one_closed_word_with_the_time_and_what_the_round_said() {
    let place = Place::new();
    assert_eq!(
        place.line(),
        "maintenance state=none at=- check=- restore=-"
    );
    place.left(How::Well, 3600, Verdict::Ok, Verdict::Ok);
    assert_eq!(
        place.line(),
        format!("maintenance state=ok at={} check=ok restore=ok", NOW - 3600)
    );
    place.left(How::Well, 60, Verdict::Ok, Verdict::NotRun);
    assert_eq!(
        place.line(),
        format!("maintenance state=ok at={} check=ok restore=-", NOW - 60)
    );
    place.left(How::Attention, 90, Verdict::Failed, Verdict::Failed);
    assert_eq!(
        place.line(),
        format!(
            "maintenance state=failed at={} check=failed restore=failed",
            NOW - 90
        )
    );
    place.left(How::Interrupted, 5, Verdict::NotRun, Verdict::NotRun);
    assert_eq!(
        place.line(),
        format!(
            "maintenance state=interrupted at={} check=- restore=-",
            NOW - 5
        )
    );
}

#[test]
fn what_stopped_says_so_with_the_time_of_the_last_round_or_none_if_there_was_none() {
    let place = Place::new();
    place.left(How::Well, STALE_AFTER + 1, Verdict::Ok, Verdict::Ok);
    assert_eq!(
        place.line(),
        format!(
            "maintenance state=stale at={} check=ok restore=ok",
            NOW - STALE_AFTER - 1
        )
    );
    let none = Place::new();
    none.pinned_ago(STALE_AFTER + 10);
    assert_eq!(
        none.line(),
        "maintenance state=stale at=- check=- restore=-"
    );
}

#[test]
fn a_record_that_cannot_be_read_is_unreadable_here_and_a_failure_in_the_summary() {
    let place = Place::new();
    fs::write(
        place.dir.path().join("maintained"),
        "not a record, /etc/shadow\n",
    )
    .unwrap();
    assert_eq!(
        place.line(),
        "maintenance state=unreadable at=- check=- restore=-"
    );
    let (left, pinned) = (
        place.dir.path().join("maintained"),
        place.dir.path().join("pin"),
    );
    let files = MaintenanceFiles {
        left: &left,
        pinned: &pinned,
    };
    assert_eq!(
        maintenance_of(&files, NOW),
        sysdeck_core::backups::summary::Maintenance::Failed
    );
}

#[test]
fn it_is_the_same_judgment_as_the_summary_for_each_record() {
    use sysdeck_core::backups::summary::Maintenance;
    let word = |m: Maintenance| match m {
        Maintenance::None => "none",
        Maintenance::Ok => "ok",
        Maintenance::Interrupted => "interrupted",
        Maintenance::Failed => "failed",
        Maintenance::Stale => "stale",
    };
    for (how, ago) in [
        (How::Well, 10),
        (How::Well, STALE_AFTER + 1),
        (How::Attention, 10),
        (How::Interrupted, STALE_AFTER + 1),
        (How::Later, 10),
    ] {
        let place = Place::new();
        place.left(how, ago, Verdict::Ok, Verdict::NotRun);
        let (left, pinned) = (
            place.dir.path().join("maintained"),
            place.dir.path().join("pin"),
        );
        let files = MaintenanceFiles {
            left: &left,
            pinned: &pinned,
        };
        let line = place.line();
        assert!(
            line.starts_with(&format!(
                "maintenance state={} ",
                word(maintenance_of(&files, NOW))
            )),
            "{how:?} {ago}: {line}"
        );
    }
}

#[test]
fn a_line_has_no_path_and_no_text_whatever_the_record_holds() {
    let place = Place::new();
    for text in [
        "maintained at=5 how=well check=ok restore=ok extra=/etc\n",
        "\u{1b}[31mx\n",
    ] {
        fs::write(place.dir.path().join("maintained"), text).unwrap();
        let line = place.line();
        assert_eq!(line, "maintenance state=unreadable at=- check=- restore=-");
        assert!(!line.contains('/') && !line.contains('\u{1b}'));
    }
}

#[test]
fn the_service_says_it_after_the_sources_and_from_the_files_it_is_told_to_read() {
    let place = Place::new();
    let at = |p: &str| place.dir.path().join(p);
    let mut paths = sysdeck_backup_cycle::Paths::system();
    paths.volumes = at("volumes");
    paths.history = at("history");
    paths.state_dir = at("state");
    paths.mount_root = at("mnt");
    for folder in [&paths.history, &paths.state_dir, &paths.mount_root] {
        fs::create_dir(folder).unwrap();
    }
    fs::write(&paths.volumes, "vg0/data /data\nvg0/home /home\n").unwrap();
    // The record is of this moment, by the clock of the machine, which is what the service uses.
    let now = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    write_maintained(
        &at("maintained"),
        &Maintained {
            at: now - 5,
            how: How::Attention,
            check: Verdict::Failed,
            restore: Verdict::NotRun,
        },
    )
    .unwrap();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let lines = rt.block_on(async {
        Local::new(paths.clone())
            .with_maintained(at("maintained"))
            .with_pinned(at("pin"))
            .calendar()
            .await
    });
    let last = lines.last().unwrap();
    assert_eq!(
        last,
        &format!(
            "maintenance state=failed at={} check=failed restore=-",
            now - 5
        )
    );
    assert_eq!(
        lines
            .iter()
            .filter(|l| l.starts_with("maintenance "))
            .count(),
        1
    );
    assert!(
        lines.len() >= 3,
        "the two sources and the maintenance: {lines:?}"
    );
}
