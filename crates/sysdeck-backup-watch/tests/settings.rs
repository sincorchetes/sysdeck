//! What the user chose, from the file, and the clock.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_watch::{follow::unix_now, settings::from_store};
use sysdeck_core::{backup_notices::BackupNotices, config::Store};
use sysdeck_testutil::TempDir;

#[test]
fn the_choices_come_from_the_file_and_the_defaults_when_there_is_none() {
    let dir = TempDir::new("settings");
    let file = dir.path().join("config.toml");
    std::fs::write(&file, "[backup_notices]\ntrouble = false\nsuccess = true\n").unwrap();
    let read = from_store(Some(Store::at(file)));
    assert_eq!((read.trouble(), read.success()), (false, true));
    assert_eq!(from_store(None), BackupNotices::default());
    let none = from_store(Some(Store::at(dir.path().join("none.toml"))));
    assert_eq!(none, BackupNotices::default());
}

#[test]
fn the_clock_is_the_time_of_the_system() {
    // After the 14th of November 2023, and not so far away that it is another clock.
    let now = unix_now();
    assert!(now > 1_700_000_000, "{now}");
    assert!(now < 4_000_000_000, "{now}");
}
