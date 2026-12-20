#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::os::unix::fs::symlink;

use sysdeck_backup_state::{Profile, StateError, load_profile};
use sysdeck_testutil::TempDir;

#[test]
fn no_file_is_the_default_profile_and_a_file_is_read_strictly() {
    let dir = TempDir::new("profile-file");
    let at = dir.path().join("backup-schedule");
    assert_eq!(load_profile(&at), Ok(Profile::default()));
    fs::write(&at, "# a week\ninterval_hours=168\n").unwrap();
    assert_eq!(load_profile(&at).unwrap().interval(), 168 * 3600);
    fs::write(&at, "interval_hours=0\n").unwrap();
    assert!(matches!(load_profile(&at), Err(StateError::Malformed(_))));
}

#[test]
fn a_link_a_folder_and_a_long_file_are_not_a_profile() {
    let dir = TempDir::new("profile-file-bad");
    let real = dir.path().join("real");
    fs::write(&real, "interval_hours=12\n").unwrap();
    let link = dir.path().join("link");
    symlink(&real, &link).unwrap();
    assert_eq!(
        load_profile(&link),
        Err(StateError::Io),
        "a link is not followed"
    );
    assert!(load_profile(dir.path()).is_err(), "a folder");
    let long = dir.path().join("long");
    fs::write(&long, format!("# {}\n", "x".repeat(5000))).unwrap();
    assert!(matches!(load_profile(&long), Err(StateError::Malformed(_))));
    let edge = dir.path().join("edge");
    let line = "interval_hours=12\n";
    fs::write(
        &edge,
        format!("{line}#{}\n", "x".repeat(4096 - line.len() - 2)),
    )
    .unwrap();
    assert_eq!(fs::metadata(&edge).unwrap().len(), 4096);
    assert!(
        load_profile(&edge).is_ok(),
        "exactly the limit is still a profile"
    );
}
