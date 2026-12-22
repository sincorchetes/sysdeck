//! What the last round of maintenance does to what `Summary` says: a round that found the data bad is an
//! error whatever the sources say, one that was cut is a warning, and nothing is said of one that did not
//! run, went well or was held back.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::os::unix::fs::symlink;

use sysdeck_backup_snap::{Source, VolumeList};
use sysdeck_backup_state::{How, Maintained, Outcome, Verdict, record_of, write_maintained};
use sysdeck_backupd::summary::{MaintenanceFiles, maintenance_of, summarize};
use sysdeck_core::backups::summary::{Health, Maintenance, Summary};
use sysdeck_testutil::TempDir;

const NOW: u64 = 1_800_000_000;

struct Place {
    dir: TempDir,
    list: VolumeList,
}

impl Place {
    fn new() -> Self {
        Self {
            dir: TempDir::new("summary-maintenance"),
            list: VolumeList::parse_all("vg0/a\nvg0/b\n").unwrap(),
        }
    }

    fn copied(&self) {
        for name in ["vg0/a", "vg0/b"] {
            record_of(
                self.dir.path(),
                &Source::parse(name).unwrap(),
                NOW - 60,
                Outcome::Done,
            )
            .unwrap();
        }
    }

    fn left(&self, how: How) {
        write_maintained(
            &self.dir.path().join("maintained"),
            &Maintained {
                at: NOW - 30,
                how,
                check: Verdict::NotRun,
                restore: Verdict::NotRun,
            },
        )
        .unwrap();
    }

    fn said(&self) -> Summary {
        summarize(
            &self.list,
            self.dir.path(),
            &self.dir.path().join("profile"),
            &MaintenanceFiles {
                left: &self.dir.path().join("maintained"),
                pinned: &self.dir.path().join("pin"),
            },
            NOW,
            false,
        )
    }
}

#[test]
fn a_round_that_found_the_data_bad_is_an_error_though_every_source_has_copied() {
    let place = Place::new();
    place.copied();
    assert_eq!(place.said().health, Health::Ok);
    place.left(How::Attention);
    let said = place.said();
    assert_eq!(said.maintenance, Maintenance::Failed);
    assert_eq!(said.health, Health::Error);
    assert_eq!(
        (
            said.sources,
            said.late,
            said.failing,
            said.offline,
            said.never
        ),
        (2, 0, 0, 0, 0),
        "the counts of the sources are their own"
    );
    assert_eq!(Summary::from_wire(said.to_wire()), Ok(said));
}

#[test]
fn a_round_that_was_cut_is_a_warning_and_not_an_error() {
    let place = Place::new();
    place.copied();
    place.left(How::Interrupted);
    let said = place.said();
    assert_eq!(
        (said.maintenance, said.health),
        (Maintenance::Interrupted, Health::Warn)
    );
    assert_eq!(Summary::from_wire(said.to_wire()), Ok(said));
}

#[test]
fn a_cut_round_does_not_lower_what_the_sources_already_say() {
    let place = Place::new();
    record_of(
        place.dir.path(),
        &Source::parse("vg0/a").unwrap(),
        NOW - 60,
        Outcome::Failed,
    )
    .unwrap();
    place.left(How::Interrupted);
    assert_eq!(
        place.said().health,
        Health::Error,
        "a source that fails stays an error"
    );
}

#[test]
fn a_round_that_went_well_or_that_never_ran_asks_for_nothing() {
    let place = Place::new();
    place.copied();
    assert_eq!(place.said().maintenance, Maintenance::None);
    assert_eq!(place.said().health, Health::Ok);
    place.left(How::Well);
    let said = place.said();
    assert_eq!(
        (said.maintenance, said.health),
        (Maintenance::Ok, Health::Ok)
    );
}

#[test]
fn a_round_held_back_by_a_copy_says_no_word_whatever_the_sources_are() {
    for sources_late in [false, true] {
        let place = Place::new();
        if !sources_late {
            place.copied();
        }
        let without = place.said();
        place.left(How::Later);
        let with = place.said();
        assert_eq!(with.maintenance, Maintenance::None);
        assert_eq!(with, without, "a word that says nothing changes nothing");
    }
}

#[test]
fn what_is_left_that_cannot_be_read_is_a_failure_and_a_link_is_not_followed() {
    let place = Place::new();
    place.copied();
    let file = place.dir.path().join("maintained");
    fs::write(&file, "nonsense\n").unwrap();
    let said = place.said();
    assert_eq!(
        (said.maintenance, said.health),
        (Maintenance::Failed, Health::Error)
    );
    fs::write(&file, "x".repeat(4000)).unwrap();
    assert_eq!(judged(&file), Maintenance::Failed);
    fs::remove_file(&file).unwrap();
    let real = place.dir.path().join("real");
    place.left(How::Well);
    fs::rename(&file, &real).unwrap();
    symlink(&real, &file).unwrap();
    assert_eq!(judged(&file), Maintenance::Failed, "a link is not followed");
    fs::remove_file(&file).unwrap();
    assert_eq!(judged(&file), Maintenance::None, "not there is no word");
}

#[test]
fn with_nothing_listed_there_is_nothing_to_say_of_the_maintenance_either() {
    let place = Place::new();
    place.left(How::Attention);
    let empty = VolumeList::parse_all("# nothing\n").unwrap();
    let said = summarize(
        &empty,
        place.dir.path(),
        &place.dir.path().join("profile"),
        &MaintenanceFiles {
            left: &place.dir.path().join("maintained"),
            pinned: &place.dir.path().join("pin"),
        },
        NOW,
        false,
    );
    assert_eq!(said, Summary::default());
}

#[test]
fn a_profile_that_cannot_be_used_is_an_error_and_says_what_the_round_left() {
    let place = Place::new();
    place.left(How::Interrupted);
    fs::write(place.dir.path().join("profile"), "banana\n").unwrap();
    let said = place.said();
    assert_eq!(
        (said.health, said.maintenance),
        (Health::Error, Maintenance::Interrupted)
    );
    assert_eq!(Summary::from_wire(said.to_wire()), Ok(said));
}

mod local {
    use super::*;
    use sysdeck_backupd::runs::{Local, Runs};

    #[test]
    fn the_service_reads_the_word_of_the_round_from_where_it_is_told_to() {
        let dir = TempDir::new("summary-maintenance-local");
        let at = |p: &str| dir.path().join(p);
        let mut paths = sysdeck_backup_cycle::Paths::system();
        paths.volumes = at("volumes");
        paths.history = at("history");
        paths.state_dir = at("state");
        paths.mount_root = at("mnt");
        for folder in [&paths.history, &paths.state_dir, &paths.mount_root] {
            fs::create_dir(folder).unwrap();
        }
        fs::write(&paths.volumes, "vg0/data /data\n").unwrap();
        write_maintained(
            &at("maintained"),
            &Maintained {
                at: 1,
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
        let said = rt.block_on(async {
            Local::new(paths.clone())
                .with_maintained(at("maintained"))
                .summary()
                .await
        });
        assert_eq!(
            (said.maintenance, said.health),
            (Maintenance::Failed, Health::Error)
        );
    }
}

/// What the word at `file` makes of the maintenance now, with no pin to count from.
fn judged(file: &std::path::Path) -> Maintenance {
    maintenance_of(
        &MaintenanceFiles {
            left: file,
            pinned: &file.with_extension("no-pin"),
        },
        NOW,
    )
}
