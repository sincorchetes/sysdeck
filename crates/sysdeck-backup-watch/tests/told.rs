//! When each kind of notice was told: bounded, strict, never half written, never followed through a link.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::os::unix::fs::{PermissionsExt, symlink};

use sysdeck_backup_watch::told::{DAY, Store, Told, due};
use sysdeck_testutil::TempDir;

const NOW: u64 = 1_800_000_000;

#[test]
fn a_notice_is_due_after_a_day_and_not_before_and_never_told_is_due() {
    assert!(due(None, NOW));
    assert!(!due(Some(NOW), NOW));
    assert!(!due(Some(NOW - DAY + 1), NOW));
    assert!(due(Some(NOW - DAY), NOW), "a day to the second is a day");
    assert!(due(Some(NOW - 5 * DAY), NOW));
}

#[test]
fn a_time_in_the_future_is_not_a_reason_to_be_silent_for_long() {
    assert!(!due(Some(NOW + 1), NOW), "a clock a little behind");
    assert!(!due(Some(NOW + DAY), NOW));
    assert!(
        due(Some(NOW + DAY + 1), NOW),
        "a clock set back by more than a day"
    );
    assert!(due(Some(u64::MAX), NOW));
}

#[test]
fn what_is_written_is_read_back_and_nothing_else_is_read() {
    for told in [
        Told::default(),
        Told {
            failing: Some(5),
            late: None,
            integrity: None,
            stale: None,
        },
        Told {
            failing: None,
            late: Some(7),
            integrity: None,
            stale: None,
        },
        Told {
            failing: Some(5),
            late: Some(u64::MAX),
            integrity: None,
            stale: None,
        },
    ] {
        assert_eq!(Told::parse(&told.render()), Some(told), "{told:?}");
    }
    assert_eq!(
        Told {
            failing: Some(5),
            late: Some(7),
            integrity: None,
            stale: None,
        }
        .render(),
        "failing 5\nlate 7\n"
    );
    for bad in [
        "failing\n",
        "failing 5",
        "failing 5\nfailing 6\n",
        "late 7\nfailing 5\n",
        "other 5\n",
        "failing 05\n",
        "failing +5\n",
        "failing 5 \n",
        "failing 18446744073709551616\n",
        "\nfailing 5\n",
        "failing 5\n\n",
        " failing 5\n",
        "failing -1\n",
        "failing 1x\n",
    ] {
        assert_eq!(Told::parse(bad), None, "{bad:?}");
    }
}

#[test]
fn the_file_is_kept_private_replaced_whole_and_read_back() {
    let dir = TempDir::new("told");
    let store = Store::in_folder(dir.path());
    assert_eq!(store.load(), Told::default(), "there is none");
    let told = Told {
        failing: Some(NOW),
        late: Some(NOW - 5),
        integrity: None,
        stale: None,
    };
    store.save(&told).unwrap();
    assert_eq!(store.load(), told);
    let mode = std::fs::metadata(dir.path().join("told"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    assert!(
        !dir.path().join("told.new").exists(),
        "nothing is left beside it"
    );
    let later = Told {
        failing: Some(NOW + 1),
        late: None,
        integrity: None,
        stale: None,
    };
    store.save(&later).unwrap();
    assert_eq!(store.load(), later);
}

#[test]
fn a_file_that_is_not_what_was_written_is_as_if_there_were_none() {
    let dir = TempDir::new("told-bad");
    let store = Store::in_folder(dir.path());
    let file = dir.path().join("told");
    for bad in ["garbage", "failing x\n", "late 1\nlate 2\n"] {
        std::fs::write(&file, bad).unwrap();
        assert_eq!(store.load(), Told::default(), "{bad:?}");
    }
    // The most that it may have, and one byte more: the same text, padded with what parse refuses.
    let line = "failing 1800000000\n";
    std::fs::write(&file, format!("{line}{}", "x".repeat(300))).unwrap();
    assert_eq!(store.load(), Told::default());
    std::fs::write(&file, line).unwrap();
    assert_eq!(store.load().failing, Some(1_800_000_000));
}

#[test]
fn a_link_in_the_place_of_the_file_is_not_followed_to_read_or_to_write() {
    let dir = TempDir::new("told-link");
    let elsewhere = dir.path().join("elsewhere");
    std::fs::write(&elsewhere, "failing 5\n").unwrap();
    symlink(&elsewhere, dir.path().join("told")).unwrap();
    let store = Store::in_folder(dir.path());
    assert_eq!(store.load(), Told::default(), "not read through a link");
    // Not written through one either: the file is replaced and the target is as it was.
    symlink(&elsewhere, dir.path().join("told.new")).unwrap();
    assert!(
        store
            .save(&Told {
                failing: Some(9),
                late: None,
                integrity: None,
                stale: None,
            })
            .is_err()
    );
    assert_eq!(std::fs::read_to_string(&elsewhere).unwrap(), "failing 5\n");
}

#[test]
fn a_folder_that_is_not_there_is_an_error_and_not_a_panic() {
    let dir = TempDir::new("told-none");
    let store = Store::in_folder(&dir.path().join("none"));
    assert_eq!(store.load(), Told::default());
    assert!(store.save(&Told::default()).is_err());
}

#[test]
fn a_day_is_a_day_and_the_longest_file_that_can_be_valid_is_read_whole() {
    assert_eq!(DAY, 86_400);
    let dir = TempDir::new("told-longest");
    let store = Store::in_folder(dir.path());
    let longest = Told {
        failing: Some(u64::MAX),
        late: Some(u64::MAX),
        integrity: None,
        stale: None,
    };
    assert!(longest.render().len() <= 128, "{}", longest.render().len());
    store.save(&longest).unwrap();
    assert_eq!(store.load(), longest);
}

#[test]
fn the_folder_of_the_state_is_the_absolute_one_of_the_user_or_the_default_one() {
    use std::{ffi::OsString, path::PathBuf};
    use sysdeck_backup_watch::told::state_folder;
    let os = |text: &str| Some(OsString::from(text));
    assert_eq!(
        state_folder(os("/s"), os("/h")),
        Some(PathBuf::from("/s/sysdeck"))
    );
    assert_eq!(
        state_folder(None, os("/h")),
        Some(PathBuf::from("/h/.local/state/sysdeck"))
    );
    assert_eq!(
        state_folder(os("relative"), os("/h")),
        Some(PathBuf::from("/h/.local/state/sysdeck"))
    );
    assert_eq!(
        state_folder(os(""), os("/h")),
        Some(PathBuf::from("/h/.local/state/sysdeck"))
    );
    assert_eq!(
        state_folder(os("/s"), None),
        Some(PathBuf::from("/s/sysdeck"))
    );
    assert_eq!(state_folder(None, None), None);
    assert_eq!(state_folder(os("relative"), None), None);
}

#[test]
fn the_check_of_the_repository_has_its_own_day_in_the_file_and_an_older_file_still_reads() {
    let all = Told {
        failing: Some(5),
        late: Some(7),
        integrity: Some(9),
        stale: None,
    };
    assert_eq!(all.render(), "failing 5\nlate 7\nintegrity 9\n");
    assert_eq!(Told::parse(&all.render()), Some(all));
    let only = Told {
        integrity: Some(9),
        stale: None,
        ..Told::default()
    };
    assert_eq!(only.render(), "integrity 9\n");
    assert_eq!(Told::parse("integrity 9\n"), Some(only));
    // A file of the version before this one has two kinds and is the same file.
    assert_eq!(
        Told::parse("failing 5\nlate 7\n"),
        Some(Told {
            failing: Some(5),
            late: Some(7),
            integrity: None,
            stale: None,
        })
    );
    for bad in [
        "integrity 9\nlate 7\n",
        "late 7\nintegrity 9\nfailing 5\n",
        "integrity 9\nintegrity 9\n",
        "integrity\n",
        "integrity 09\n",
        "integrity 9",
    ] {
        assert_eq!(Told::parse(bad), None, "{bad:?}");
    }
}

#[test]
fn the_longest_file_with_four_kinds_is_read_whole_and_what_is_over_is_not() {
    let dir = TempDir::new("told-three");
    let store = Store::in_folder(dir.path());
    let longest = Told {
        failing: Some(u64::MAX),
        late: Some(u64::MAX),
        integrity: Some(u64::MAX),
        stale: Some(u64::MAX),
    };
    let text = longest.render();
    assert_eq!(text.len(), 29 + 26 + 31 + 27);
    store.save(&longest).unwrap();
    assert_eq!(store.load(), longest);
    // The reading is cut at 128 bytes: what is longer than any valid file is refused, never taken.
    std::fs::write(dir.path().join("told"), format!("{text}{}", "x".repeat(11))).unwrap();
    assert_eq!(store.load(), Told::default());
}

#[test]
fn a_maintenance_that_stopped_has_its_own_day_in_the_file_and_the_older_files_still_read() {
    let told = Told {
        failing: Some(5),
        late: Some(7),
        integrity: Some(9),
        stale: Some(11),
    };
    assert_eq!(told.render(), "failing 5\nlate 7\nintegrity 9\nstale 11\n");
    assert_eq!(Told::parse(&told.render()), Some(told));
    let only = Told {
        stale: Some(11),
        ..Told::default()
    };
    assert_eq!(only.render(), "stale 11\n");
    assert_eq!(Told::parse("stale 11\n"), Some(only));
    // A file of the two versions before this one is the same file.
    assert!(Told::parse("failing 5\nlate 7\nintegrity 9\n").is_some());
    assert!(Told::parse("failing 5\nlate 7\n").is_some());
    for bad in [
        "stale 11\nintegrity 9\n",
        "stale 11\nstale 11\n",
        "stale\n",
        "stale 011\n",
        "stale 11",
        "stales 11\n",
    ] {
        assert_eq!(Told::parse(bad), None, "{bad:?}");
    }
}
