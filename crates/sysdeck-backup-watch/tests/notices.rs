//! What is worth telling, from the summary alone.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_watch::{
    notices::{Notice, Notices},
    told::{DAY, Told},
};
use sysdeck_core::{
    backup_notices::BackupNotices,
    backups::summary::{Health, Summary},
};

const NOW: u64 = 1_800_000_000;

fn failing(sources: u32) -> Summary {
    Summary {
        health: Health::Error,
        sources: 4,
        failing: sources,
        ..Summary::default()
    }
}

fn late(sources: u32, hours: Option<u64>) -> Summary {
    Summary {
        health: Health::Warn,
        sources: 4,
        late: sources,
        oldest_good_seconds: hours.map(|h| h * 3600 + 59),
        ..Summary::default()
    }
}

fn observe(notices: &mut Notices, summary: &Summary, now: u64, told: &mut Told) -> Vec<Notice> {
    notices.observe(summary, now, &BackupNotices::default(), told)
}

#[test]
fn a_backup_that_fails_is_told_once_in_a_day_and_again_after_it() {
    let (mut notices, mut told) = (Notices::default(), Told::default());
    let said = observe(&mut notices, &failing(2), NOW, &mut told);
    assert_eq!(said, [Notice::Failing { sources: 2 }]);
    assert_eq!(told.failing, Some(NOW));
    assert!(observe(&mut notices, &failing(2), NOW + 60, &mut told).is_empty());
    assert!(observe(&mut notices, &failing(3), NOW + DAY - 1, &mut told).is_empty());
    assert_eq!(
        told.failing,
        Some(NOW),
        "what was not told does not move the day"
    );
    let again = observe(&mut notices, &failing(3), NOW + DAY, &mut told);
    assert_eq!(again, [Notice::Failing { sources: 3 }]);
    assert_eq!(told.failing, Some(NOW + DAY));
}

#[test]
fn what_fails_that_is_not_a_source_is_told_with_no_number() {
    let summary = Summary {
        health: Health::Error,
        ..Summary::default()
    };
    let said = observe(&mut Notices::default(), &summary, NOW, &mut Told::default());
    assert_eq!(said, [Notice::Failing { sources: 0 }]);
}

#[test]
fn a_backup_that_is_late_is_told_with_how_old_the_oldest_good_copy_is() {
    let (mut notices, mut told) = (Notices::default(), Told::default());
    let said = observe(&mut notices, &late(1, Some(60)), NOW, &mut told);
    assert_eq!(
        said,
        [Notice::Late {
            sources: 1,
            hours: Some(60)
        }]
    );
    assert_eq!(told.late, Some(NOW));
    assert_eq!(told.failing, None, "each kind has its own day");
    assert!(observe(&mut notices, &late(1, Some(60)), NOW + 5, &mut told).is_empty());
    let never = observe(&mut notices, &late(2, None), NOW + DAY, &mut told);
    assert_eq!(
        never,
        [Notice::Late {
            sources: 2,
            hours: None
        }]
    );
}

#[test]
fn a_failure_and_a_late_one_are_two_notices_and_each_has_its_own_day() {
    let (mut notices, mut told) = (Notices::default(), Told::default());
    let both = Summary {
        late: 1,
        ..failing(1)
    };
    let said = observe(&mut notices, &both, NOW, &mut told);
    assert_eq!(
        said,
        [
            Notice::Failing { sources: 1 },
            Notice::Late {
                sources: 1,
                hours: None
            }
        ]
    );
    told.late = None;
    let said = observe(&mut notices, &both, NOW + 1, &mut told);
    assert_eq!(
        said,
        [Notice::Late {
            sources: 1,
            hours: None
        }]
    );
}

#[test]
fn nothing_wrong_tells_nothing_and_a_disk_that_is_away_is_not_a_notice() {
    let (mut notices, mut told) = (Notices::default(), Told::default());
    let fine = Summary {
        health: Health::Ok,
        sources: 2,
        ..Summary::default()
    };
    let away = Summary {
        health: Health::Warn,
        sources: 2,
        offline: 1,
        ..Summary::default()
    };
    for summary in [Summary::default(), fine, away] {
        assert!(
            observe(&mut notices, &summary, NOW, &mut told).is_empty(),
            "{summary:?}"
        );
    }
    assert_eq!(told, Told::default());
}

#[test]
fn trouble_that_the_user_turned_off_is_not_told_and_is_not_marked_as_told() {
    let (mut notices, mut told) = (Notices::default(), Told::default());
    let off = BackupNotices {
        trouble: Some(false),
        success: None,
    };
    let both = Summary {
        late: 1,
        ..failing(1)
    };
    assert!(notices.observe(&both, NOW, &off, &mut told).is_empty());
    assert_eq!(told, Told::default(), "so turning it on tells it");
    assert_eq!(
        notices
            .observe(&both, NOW, &BackupNotices::default(), &mut told)
            .len(),
        2
    );
}

#[test]
fn a_backup_that_ends_well_is_told_only_if_chosen_and_only_when_a_run_ends() {
    let on = BackupNotices {
        trouble: None,
        success: Some(true),
    };
    let going = Summary {
        health: Health::Ok,
        running: true,
        sources: 1,
        ..Summary::default()
    };
    let done = Summary {
        running: false,
        ..going
    };
    let mut told = Told::default();
    let mut notices = Notices::default();
    assert!(
        notices.observe(&done, NOW, &on, &mut told).is_empty(),
        "no run was seen going"
    );
    assert!(notices.observe(&going, NOW, &on, &mut told).is_empty());
    assert!(notices.observe(&going, NOW, &on, &mut told).is_empty());
    assert_eq!(
        notices.observe(&done, NOW, &on, &mut told),
        [Notice::Finished]
    );
    assert!(
        notices.observe(&done, NOW, &on, &mut told).is_empty(),
        "once"
    );
    let mut off = Notices::default();
    off.observe(&going, NOW, &BackupNotices::default(), &mut told);
    assert!(
        off.observe(&done, NOW, &BackupNotices::default(), &mut told)
            .is_empty(),
        "not chosen"
    );
}

#[test]
fn a_run_that_ends_with_something_wrong_is_not_told_as_finished() {
    let on = BackupNotices {
        trouble: Some(false),
        success: Some(true),
    };
    let going = Summary {
        health: Health::Ok,
        running: true,
        sources: 2,
        ..Summary::default()
    };
    for after in [
        Summary {
            health: Health::Warn,
            late: 1,
            ..going
        },
        Summary {
            health: Health::Error,
            failing: 1,
            ..going
        },
    ] {
        let after = Summary {
            running: false,
            ..after
        };
        let mut notices = Notices::default();
        let mut told = Told::default();
        notices.observe(&going, NOW, &on, &mut told);
        assert!(
            notices.observe(&after, NOW, &on, &mut told).is_empty(),
            "{after:?}"
        );
    }
}
