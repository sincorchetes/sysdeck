//! A maintenance that has stopped: no round that ran for more than two weeks, counted from the last one or,
//! when none ever ran, from the moment the repository was pinned.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::os::unix::fs::symlink;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sysdeck_backup_snap::{Source, VolumeList};
use sysdeck_backup_state::{
    How, Maintained, Outcome, STALE_AFTER, Verdict, record_of, write_maintained,
};
use sysdeck_backupd::summary::{MaintenanceFiles, maintenance_of, summarize};
use sysdeck_core::backups::summary::{Health, Maintenance, Summary};
use sysdeck_testutil::TempDir;

const NOW: u64 = 1_800_000_000;

struct Place {
    dir: TempDir,
}

impl Place {
    fn new() -> Self {
        Self {
            dir: TempDir::new("summary-stale"),
        }
    }

    fn left_ago(&self, how: How, ago: u64) {
        write_maintained(
            &self.dir.path().join("maintained"),
            &Maintained {
                at: NOW - ago,
                how,
                check: Verdict::NotRun,
                restore: Verdict::NotRun,
            },
        )
        .unwrap();
    }

    /// The repository was pinned `ago` seconds before `NOW`.
    fn pinned_ago(&self, ago: u64) {
        let pin = self.dir.path().join("pin");
        fs::write(&pin, "a".repeat(64)).unwrap();
        let at = UNIX_EPOCH + Duration::from_secs(NOW - ago);
        fs::File::options()
            .write(true)
            .open(&pin)
            .unwrap()
            .set_modified(at)
            .unwrap();
    }

    fn files(&self) -> (std::path::PathBuf, std::path::PathBuf) {
        (
            self.dir.path().join("maintained"),
            self.dir.path().join("pin"),
        )
    }

    fn maintenance(&self) -> Maintenance {
        let (left, pinned) = self.files();
        maintenance_of(
            &MaintenanceFiles {
                left: &left,
                pinned: &pinned,
            },
            NOW,
        )
    }
}

#[test]
fn a_round_that_went_well_is_stale_after_two_weeks_to_the_second_and_not_before() {
    let place = Place::new();
    place.left_ago(How::Well, STALE_AFTER);
    assert_eq!(place.maintenance(), Maintenance::Ok, "exactly two weeks");
    place.left_ago(How::Well, STALE_AFTER + 1);
    assert_eq!(place.maintenance(), Maintenance::Stale);
    place.left_ago(How::Well, 7 * 86_400);
    assert_eq!(place.maintenance(), Maintenance::Ok, "a week is the period");
    place.left_ago(How::Well, 0);
    assert_eq!(place.maintenance(), Maintenance::Ok);
}

#[test]
fn a_round_that_failed_or_was_cut_stays_what_it_was_however_old() {
    let place = Place::new();
    place.pinned_ago(100 * 86_400);
    place.left_ago(How::Attention, 90 * 86_400);
    assert_eq!(
        place.maintenance(),
        Maintenance::Failed,
        "not hidden by the age"
    );
    place.left_ago(How::Interrupted, 90 * 86_400);
    assert_eq!(place.maintenance(), Maintenance::Interrupted);
}

#[test]
fn the_age_is_counted_from_the_pin_when_no_round_ever_ran() {
    let place = Place::new();
    assert_eq!(
        place.maintenance(),
        Maintenance::None,
        "no round and no pin: nothing is expected"
    );
    place.pinned_ago(STALE_AFTER);
    assert_eq!(
        place.maintenance(),
        Maintenance::None,
        "set up two weeks ago to the second"
    );
    place.pinned_ago(STALE_AFTER + 1);
    assert_eq!(
        place.maintenance(),
        Maintenance::Stale,
        "and the timer never came"
    );
    place.pinned_ago(86_400);
    assert_eq!(place.maintenance(), Maintenance::None, "just set up");
}

#[test]
fn the_round_that_ran_is_the_reference_and_not_the_pin() {
    let place = Place::new();
    place.pinned_ago(200 * 86_400);
    place.left_ago(How::Well, 86_400);
    assert_eq!(
        place.maintenance(),
        Maintenance::Ok,
        "a round of yesterday on a repository of long ago"
    );
    // A round that was held back is no word and counts from the pin, which is what it is.
    place.left_ago(How::Later, 86_400);
    assert_eq!(place.maintenance(), Maintenance::Stale);
}

#[test]
fn a_clock_that_was_set_back_never_says_that_it_stopped() {
    let place = Place::new();
    place.left_ago(How::Well, 0);
    let (left, pinned) = place.files();
    let early = MaintenanceFiles {
        left: &left,
        pinned: &pinned,
    };
    assert_eq!(maintenance_of(&early, NOW - 100 * 86_400), Maintenance::Ok);
}

#[test]
fn only_the_time_of_the_pin_is_looked_at_never_a_link_nor_a_folder() {
    let place = Place::new();
    let pin = place.dir.path().join("pin");
    let real = place.dir.path().join("real");
    fs::write(&real, "x").unwrap();
    fs::File::options()
        .write(true)
        .open(&real)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(NOW - 100 * 86_400))
        .unwrap();
    symlink(&real, &pin).unwrap();
    assert_eq!(place.maintenance(), Maintenance::None, "a link is no time");
    fs::remove_file(&pin).unwrap();
    fs::create_dir(&pin).unwrap();
    assert_eq!(
        place.maintenance(),
        Maintenance::None,
        "a folder is no time"
    );
}

#[test]
fn a_maintenance_that_stopped_is_a_warning_and_no_more_whatever_the_sources_say() {
    let place = Place::new();
    let list = VolumeList::parse_all("vg0/a\nvg0/b\n").unwrap();
    for name in ["vg0/a", "vg0/b"] {
        record_of(
            place.dir.path(),
            &Source::parse(name).unwrap(),
            NOW - 60,
            Outcome::Done,
        )
        .unwrap();
    }
    place.left_ago(How::Well, STALE_AFTER + 5);
    let (left, pinned) = place.files();
    let said = |dir: &TempDir| {
        summarize(
            &list,
            dir.path(),
            &dir.path().join("profile"),
            &MaintenanceFiles {
                left: &left,
                pinned: &pinned,
            },
            NOW,
            false,
        )
    };
    let stale = said(&place.dir);
    assert_eq!(
        (stale.maintenance, stale.health),
        (Maintenance::Stale, Health::Warn)
    );
    assert_eq!(Summary::from_wire(stale.to_wire()), Ok(stale));
    // A source that fails is still the error that it was.
    record_of(
        place.dir.path(),
        &Source::parse("vg0/a").unwrap(),
        NOW - 30,
        Outcome::Failed,
    )
    .unwrap();
    assert_eq!(said(&place.dir).health, Health::Error);
}

mod local {
    use super::*;
    use sysdeck_backupd::runs::{Local, Runs};

    #[test]
    fn the_service_counts_from_the_pin_and_the_word_it_is_told_to() {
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
        fs::write(&paths.volumes, "vg0/data /data\n").unwrap();
        // The pin is old by the real clock: the service counts from now, which is not the clock of the tests.
        let long_ago = SystemTime::now() - Duration::from_secs(STALE_AFTER + 3600);
        fs::write(at("pin"), "a".repeat(64)).unwrap();
        fs::File::options()
            .write(true)
            .open(at("pin"))
            .unwrap()
            .set_modified(long_ago)
            .unwrap();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let said = rt.block_on(async {
            Local::new(paths.clone())
                .with_maintained(at("maintained"))
                .with_pinned(at("pin"))
                .summary()
                .await
        });
        assert_eq!(
            (said.maintenance, said.health),
            (Maintenance::Stale, Health::Warn)
        );
        let not = rt.block_on(async {
            Local::new(paths.clone())
                .with_maintained(at("maintained"))
                .with_pinned(at("no-pin"))
                .summary()
                .await
        });
        assert_eq!(not.maintenance, Maintenance::None);
    }
}
