//! What the last round of maintenance of the repository makes the user be told, from the summary alone.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_watch::{
    notices::{Notice, Notices},
    told::{DAY, Told},
};
use sysdeck_core::{
    backup_notices::BackupNotices,
    backups::summary::{Health, Maintenance, Summary},
};

const NOW: u64 = 1_800_000_000;

/// Every source has copied and the round of maintenance says `maintenance`.
fn after(maintenance: Maintenance) -> Summary {
    Summary {
        health: match maintenance {
            Maintenance::Failed => Health::Error,
            Maintenance::Interrupted => Health::Warn,
            _ => Health::Ok,
        },
        sources: 2,
        oldest_good_seconds: Some(60),
        maintenance,
        ..Summary::default()
    }
}

fn observe(notices: &mut Notices, summary: &Summary, now: u64, told: &mut Told) -> Vec<Notice> {
    notices.observe(summary, now, &BackupNotices::default(), told)
}

#[test]
fn a_check_that_found_the_data_bad_is_told_as_that_and_not_as_a_backup_that_fails() {
    let (mut notices, mut told) = (Notices::default(), Told::default());
    let said = observe(&mut notices, &after(Maintenance::Failed), NOW, &mut told);
    assert_eq!(said, [Notice::Integrity]);
    assert_eq!(told.integrity, Some(NOW));
    assert_eq!(
        told.failing, None,
        "no source fails, so that day is not used"
    );
}

#[test]
fn it_is_told_once_in_a_day_with_a_day_of_its_own() {
    let (mut notices, mut told) = (Notices::default(), Told::default());
    let failed = after(Maintenance::Failed);
    assert_eq!(
        observe(&mut notices, &failed, NOW, &mut told),
        [Notice::Integrity]
    );
    assert!(observe(&mut notices, &failed, NOW + 60, &mut told).is_empty());
    assert!(observe(&mut notices, &failed, NOW + DAY - 1, &mut told).is_empty());
    assert_eq!(
        told.integrity,
        Some(NOW),
        "what was not told does not move the day"
    );
    assert_eq!(
        observe(&mut notices, &failed, NOW + DAY, &mut told),
        [Notice::Integrity]
    );
    // A backup that fails is told on its own day, and the check does not take it.
    let both = Summary {
        failing: 1,
        ..failed
    };
    let said = observe(&mut notices, &both, NOW + DAY + 5, &mut told);
    assert_eq!(said, [Notice::Failing { sources: 1 }]);
}

#[test]
fn a_check_and_a_source_that_fail_together_are_two_notices() {
    let both = Summary {
        failing: 1,
        ..after(Maintenance::Failed)
    };
    let said = observe(&mut Notices::default(), &both, NOW, &mut Told::default());
    assert_eq!(said, [Notice::Failing { sources: 1 }, Notice::Integrity]);
}

#[test]
fn a_round_that_was_only_cut_a_round_that_went_well_and_none_at_all_tell_nothing() {
    for maintenance in [Maintenance::Interrupted, Maintenance::Ok, Maintenance::None] {
        let (mut notices, mut told) = (Notices::default(), Told::default());
        assert!(
            observe(&mut notices, &after(maintenance), NOW, &mut told).is_empty(),
            "{maintenance:?}"
        );
        assert_eq!(told, Told::default());
    }
}

#[test]
fn the_user_who_chose_no_notices_of_trouble_is_told_nothing_of_it() {
    let silent = BackupNotices {
        trouble: Some(false),
        success: Some(false),
    };
    let mut told = Told::default();
    let said = Notices::default().observe(&after(Maintenance::Failed), NOW, &silent, &mut told);
    assert!(said.is_empty());
    assert_eq!(told, Told::default());
}

#[test]
fn a_maintenance_that_stopped_is_told_once_in_a_day_with_a_day_of_its_own() {
    let (mut notices, mut told) = (Notices::default(), Told::default());
    let stopped = Summary {
        health: Health::Warn,
        ..after(Maintenance::Stale)
    };
    assert_eq!(
        observe(&mut notices, &stopped, NOW, &mut told),
        [Notice::Stale]
    );
    assert_eq!(
        (told.stale, told.integrity, told.failing),
        (Some(NOW), None, None)
    );
    assert!(observe(&mut notices, &stopped, NOW + 60, &mut told).is_empty());
    assert!(observe(&mut notices, &stopped, NOW + DAY - 1, &mut told).is_empty());
    assert_eq!(
        told.stale,
        Some(NOW),
        "what was not told does not move the day"
    );
    assert_eq!(
        observe(&mut notices, &stopped, NOW + DAY, &mut told),
        [Notice::Stale]
    );
}

#[test]
fn a_maintenance_that_stopped_is_told_with_a_source_that_is_late_and_not_in_its_place() {
    let both = Summary {
        late: 1,
        health: Health::Warn,
        ..after(Maintenance::Stale)
    };
    let said = observe(&mut Notices::default(), &both, NOW, &mut Told::default());
    assert_eq!(
        said,
        [
            Notice::Stale,
            Notice::Late {
                sources: 1,
                hours: Some(0)
            }
        ]
    );
}

#[test]
fn the_user_who_chose_no_notices_of_trouble_is_not_told_that_it_stopped() {
    let silent = BackupNotices {
        trouble: Some(false),
        success: Some(false),
    };
    let stopped = Summary {
        health: Health::Warn,
        ..after(Maintenance::Stale)
    };
    let mut told = Told::default();
    assert!(
        Notices::default()
            .observe(&stopped, NOW, &silent, &mut told)
            .is_empty()
    );
    assert_eq!(told, Told::default());
}
