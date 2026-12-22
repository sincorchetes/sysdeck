//! What `Summary` says of the calendar, from real records and a real profile, with the same rules of
//! lateness as `Status`: numbers and a state, whatever the sources are called.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_snap::{Source, VolumeList};
use sysdeck_backup_state::{Outcome, record_of};
use sysdeck_backupd::summary::{MaintenanceFiles, summarize, unreadable};
use sysdeck_core::backups::summary::{Health, Maintenance, Summary};
use sysdeck_testutil::TempDir;

const H: u64 = 3600;
const NOW: u64 = 1_800_000_000;
const FS: &str = "d850e6f5-459f-44da-b3be-9a0168fd2c10";

struct Place {
    dir: TempDir,
    list: VolumeList,
}

impl Place {
    fn new(list: &str) -> Self {
        Self {
            dir: TempDir::new("summary"),
            list: VolumeList::parse_all(list).unwrap(),
        }
    }

    fn record(&self, source: &str, ago: u64, outcome: Outcome) {
        record_of(
            self.dir.path(),
            &Source::parse(source).unwrap(),
            NOW - ago,
            outcome,
        )
        .unwrap();
    }

    fn said_running(&self, running: bool) -> Summary {
        summarize(
            &self.list,
            self.dir.path(),
            &self.dir.path().join("profile"),
            &MaintenanceFiles {
                left: &self.dir.path().join("maintained"),
                pinned: &self.dir.path().join("pin"),
            },
            NOW,
            running,
        )
    }

    fn said(&self) -> Summary {
        self.said_running(false)
    }
}

#[test]
fn nothing_listed_is_nothing_to_say_and_a_run_that_goes_is_said_all_the_same() {
    let place = Place::new("# nothing\n");
    assert_eq!(place.said(), Summary::default());
    assert_eq!(place.said().health, Health::None);
    assert_eq!(
        place.said_running(true),
        Summary {
            running: true,
            ..Summary::default()
        }
    );
}

#[test]
fn a_source_nothing_has_tried_is_fine_and_has_never_had_a_copy() {
    let place = Place::new("vg0/data\n");
    assert_eq!(
        place.said(),
        Summary {
            health: Health::Ok,
            sources: 1,
            never: 1,
            ..Summary::default()
        }
    );
}

#[test]
fn a_good_copy_is_fine_and_the_age_is_that_of_the_oldest_good_copy_of_all() {
    let place = Place::new(&format!("vg0/data\nzfs:tank/home\nbtrfs:{FS}/@home\n"));
    place.record("vg0/data", 2 * H, Outcome::Done);
    place.record("zfs:tank/home", 30 * H, Outcome::Done);
    place.record(&format!("btrfs:{FS}/@home"), 5 * H, Outcome::Done);
    assert_eq!(
        place.said(),
        Summary {
            health: Health::Ok,
            oldest_good_seconds: Some(30 * H),
            sources: 3,
            ..Summary::default()
        }
    );
}

#[test]
fn a_copy_is_late_past_the_age_of_the_profile_and_not_at_it() {
    // The default allows twice the interval and not less than 48 hours.
    let at_the_age = Place::new("vg0/data\n");
    at_the_age.record("vg0/data", 48 * H, Outcome::Done);
    assert_eq!(
        (at_the_age.said().health, at_the_age.said().late),
        (Health::Ok, 0)
    );
    let past = Place::new("vg0/data\n");
    past.record("vg0/data", 48 * H + 1, Outcome::Done);
    let said = past.said();
    assert_eq!((said.health, said.late), (Health::Warn, 1));
    assert_eq!(said.oldest_good_seconds, Some(48 * H + 1));
}

#[test]
fn a_disk_that_is_away_is_a_warning_and_a_repository_that_is_busy_is_not() {
    let away = Place::new("vg0/data\n");
    away.record("vg0/data", H, Outcome::Offline);
    let said = away.said();
    assert_eq!(
        (said.health, said.offline, said.never),
        (Health::Warn, 1, 1)
    );
    let busy = Place::new("vg0/data\n");
    busy.record("vg0/data", H, Outcome::Busy);
    let said = busy.said();
    assert_eq!(
        (said.health, said.offline, said.failing),
        (Health::Ok, 0, 0)
    );
}

#[test]
fn a_failure_and_another_repository_are_an_error_and_a_late_one_that_fails_is_both() {
    for outcome in [Outcome::Failed, Outcome::Wrong] {
        let place = Place::new("vg0/data\nvg0/home\n");
        place.record("vg0/data", H, outcome);
        place.record("vg0/home", H, Outcome::Done);
        let said = place.said();
        assert_eq!(
            (said.health, said.failing, said.sources),
            (Health::Error, 1, 2)
        );
        assert_eq!(said.oldest_good_seconds, Some(H));
    }
    let place = Place::new("vg0/data\n");
    place.record("vg0/data", 60 * H, Outcome::Done);
    place.record("vg0/data", H, Outcome::Failed);
    let said = place.said();
    assert_eq!(
        (said.health, said.failing, said.late),
        (Health::Error, 1, 1)
    );
    assert_eq!(
        said.oldest_good_seconds,
        Some(60 * H),
        "the failure did not make a good copy"
    );
}

#[test]
fn what_is_worse_wins_and_the_counts_are_each_their_own() {
    let place = Place::new("vg0/a\nvg0/b\nvg0/c\nvg0/d\n");
    place.record("vg0/a", H, Outcome::Done);
    place.record("vg0/b", H, Outcome::Offline);
    place.record("vg0/c", H, Outcome::Failed);
    assert_eq!(
        place.said(),
        Summary {
            health: Health::Error,
            running: false,
            oldest_good_seconds: Some(H),
            sources: 4,
            late: 0,
            failing: 1,
            offline: 1,
            never: 3,
            maintenance: Maintenance::None,
        }
    );
}

#[test]
fn a_record_that_cannot_be_read_is_a_source_that_fails_and_does_not_hide_the_others() {
    let place = Place::new("vg0/a\nvg0/b\n");
    place.record("vg0/a", 3 * H, Outcome::Done);
    std::fs::write(place.dir.path().join("vg0~b"), "garbage").unwrap();
    let said = place.said();
    assert_eq!(
        (said.health, said.failing, said.sources),
        (Health::Error, 1, 2)
    );
    assert_eq!(said.oldest_good_seconds, Some(3 * H));
}

#[test]
fn a_profile_that_cannot_be_used_is_an_error_with_the_sources_and_nothing_else() {
    let place = Place::new("vg0/a\nvg0/b\n");
    place.record("vg0/a", H, Outcome::Done);
    std::fs::write(place.dir.path().join("profile"), "interval_hours=banana\n").unwrap();
    assert_eq!(
        place.said(),
        Summary {
            health: Health::Error,
            sources: 2,
            ..Summary::default()
        }
    );
}

#[test]
fn what_cannot_be_said_of_the_list_is_an_error_and_says_whether_a_run_goes() {
    assert_eq!(
        unreadable(false),
        Summary {
            health: Health::Error,
            ..Summary::default()
        }
    );
    assert_eq!(
        unreadable(true),
        Summary {
            health: Health::Error,
            running: true,
            ..Summary::default()
        }
    );
}

mod local {
    use super::*;
    use sysdeck_backup_lvm::{FileJournal, RunLock};
    use sysdeck_backup_snap::{Journal, LvmName, Owned, RunId, SnapshotName};
    use sysdeck_backupd::runs::{Local, Runs};

    fn paths(dir: &TempDir, volumes: Option<&str>) -> sysdeck_backup_cycle::Paths {
        let at = |p: &str| dir.path().join(p);
        let mut paths = sysdeck_backup_cycle::Paths::system();
        paths.volumes = at("volumes");
        paths.history = at("history");
        paths.state_dir = at("state");
        paths.mount_root = at("mnt");
        for folder in [&paths.history, &paths.state_dir, &paths.mount_root] {
            std::fs::create_dir(folder).unwrap();
        }
        if let Some(text) = volumes {
            std::fs::write(&paths.volumes, text).unwrap();
        }
        paths
    }

    fn summary(paths: &sysdeck_backup_cycle::Paths) -> Summary {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async { Local::new(paths.clone()).summary().await })
    }

    #[test]
    fn the_service_says_it_from_its_files_and_whether_a_run_holds_its_lock() {
        let dir = TempDir::new("summary-local");
        let paths = paths(&dir, Some("vg0/data /data\nzfs:tank/home\n"));
        let said = summary(&paths);
        assert_eq!(
            (said.health, said.sources, said.never, said.running),
            (Health::Ok, 2, 2, false)
        );
        let owned = Owned {
            vg: LvmName::new("vg0").unwrap(),
            snapshot: SnapshotName::new(NOW, RunId::new(7)).unwrap(),
            mount: None,
        };
        FileJournal::new(&paths.state_dir, &paths.mount_root)
            .record(RunId::new(7), &owned)
            .unwrap();
        assert!(
            !summary(&paths).running,
            "a run that left a journal and holds no lock is not going"
        );
        let held = RunLock::take(&paths.state_dir, RunId::new(7)).unwrap();
        assert!(summary(&paths).running);
        held.release();
    }

    #[test]
    fn a_list_that_cannot_be_read_is_an_error_and_not_nothing() {
        let dir = TempDir::new("summary-local-none");
        let paths = paths(&dir, None);
        assert_eq!(summary(&paths).health, Health::Error);
        std::fs::write(&paths.volumes, "not a volume\n").unwrap();
        assert_eq!(summary(&paths).health, Health::Error);
    }
}
