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
        },
        Told {
            failing: None,
            late: Some(7),
        },
        Told {
            failing: Some(5),
            late: Some(u64::MAX),
        },
    ] {
        assert_eq!(Told::parse(&told.render()), Some(told), "{told:?}");
    }
    assert_eq!(
        Told {
            failing: Some(5),
            late: Some(7)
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
                late: None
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
    };
    assert!(longest.render().len() <= 64, "{}", longest.render().len());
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
