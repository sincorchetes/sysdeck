//! The folder as the writer holds it: one name at a time, never a path, never a link, and the ways
//! of taking back what a restore left.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::os::unix::fs::symlink;

use sysdeck_backup_restore::{Dir, RestoreError, remove_all, sweep};
use sysdeck_testutil::TempDir;

fn folder(name: &str) -> (TempDir, Dir) {
    let dir = TempDir::new(name);
    let open = Dir::open(dir.path()).unwrap();
    (dir, open)
}

#[test]
fn every_operation_takes_one_plain_name_and_nothing_that_is_a_path() {
    let (dir, d) = folder("dir-names");
    fs::create_dir(dir.path().join("sub")).unwrap();
    fs::write(dir.path().join("sub/inner"), b"x").unwrap();
    for bad in ["", ".", "..", "sub/inner", "/etc", "a\0b", "../x", "sub/"] {
        assert!(d.child(bad).is_err(), "child {bad:?}");
        assert!(d.make_dir(bad).is_err(), "make_dir {bad:?}");
        assert!(d.create_file(bad).is_err(), "create_file {bad:?}");
        assert!(d.symlink("x", bad).is_err(), "symlink {bad:?}");
        assert!(d.unlink(bad).is_err(), "unlink {bad:?}");
        assert!(d.remove_dir(bad).is_err(), "remove_dir {bad:?}");
        assert!(
            d.rename_noreplace(bad, "ok").is_err(),
            "rename from {bad:?}"
        );
        assert!(d.rename_noreplace("sub", bad).is_err(), "rename to {bad:?}");
    }
    assert!(
        dir.path().join("sub/inner").exists(),
        "nothing was touched by the refused ones"
    );
    assert!(d.child("sub").is_ok());
}

#[test]
fn a_link_is_never_opened_as_a_folder_and_a_name_that_is_taken_is_never_made_again() {
    let (dir, d) = folder("dir-links");
    fs::create_dir(dir.path().join("real")).unwrap();
    symlink("real", dir.path().join("link")).unwrap();
    assert!(
        d.child("link").is_err(),
        "a link to a folder is not a folder"
    );
    assert_eq!(d.make_dir("real").err(), Some(RestoreError::Duplicate));
    assert_eq!(d.make_dir("link").err(), Some(RestoreError::Duplicate));
    d.create_file("f").unwrap();
    assert_eq!(d.create_file("f").err(), Some(RestoreError::Duplicate));
    assert_eq!(
        d.create_file("link").err(),
        Some(RestoreError::Duplicate),
        "not through a link either"
    );
    assert_eq!(d.symlink("x", "f").err(), Some(RestoreError::Duplicate));
    assert_eq!(
        d.rename_noreplace("f", "real").err(),
        Some(RestoreError::Duplicate)
    );
    assert!(
        dir.path().join("f").exists(),
        "and what was renamed is still where it was"
    );
    assert!(
        Dir::open(&dir.path().join("link")).is_err(),
        "the top folder is not a link either"
    );
}

fn deep(base: &std::path::Path, levels: usize) {
    let mut path = base.to_path_buf();
    for _ in 0..levels {
        path.push("d");
    }
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join(".sysdeck-restore-0000000000000001-1"), b"x").unwrap();
}

#[test]
fn a_tree_deeper_than_a_restore_can_make_is_not_walked() {
    let (dir, d) = folder("dir-deep");
    deep(dir.path(), 256);
    assert_eq!(sweep(&d), Ok(1), "256 levels is walked");
    remove_all(&d).unwrap();
    assert!(fs::read_dir(dir.path()).unwrap().next().is_none());
    deep(dir.path(), 257);
    assert_eq!(sweep(&d), Err(RestoreError::TooDeep));
    assert_eq!(remove_all(&d), Err(RestoreError::TooDeep));
}

#[test]
fn the_sweep_takes_only_the_temporary_files_of_a_restore_and_the_removal_takes_all() {
    let (dir, d) = folder("dir-sweep");
    fs::create_dir(dir.path().join("sub")).unwrap();
    for name in [
        ".sysdeck-restore-00000000000000ab-1",
        "sub/.sysdeck-restore-00000000000000ab-2",
    ] {
        fs::write(dir.path().join(name), b"x").unwrap();
    }
    fs::create_dir(dir.path().join(".sysdeck-restore-a-folder")).unwrap();
    symlink("sub", dir.path().join(".sysdeck-restore-a-link")).unwrap();
    for name in ["keep", "sub/keep", ".sysdeck-restoreX", "restore"] {
        fs::write(dir.path().join(name), b"mine").unwrap();
    }
    assert_eq!(
        sweep(&d),
        Ok(2),
        "two files; neither the folder nor the link is a temporary file"
    );
    for kept in [
        "keep",
        "sub/keep",
        ".sysdeck-restoreX",
        "restore",
        ".sysdeck-restore-a-folder",
    ] {
        assert!(dir.path().join(kept).exists(), "{kept}");
    }
    assert!(fs::symlink_metadata(dir.path().join(".sysdeck-restore-a-link")).is_ok());
    remove_all(&d).unwrap();
    assert!(
        fs::read_dir(dir.path()).unwrap().next().is_none(),
        "all of it, and the folder stays"
    );
}

#[test]
fn the_room_and_the_emptiness_of_a_folder_are_told() {
    let (dir, d) = folder("dir-room");
    assert!(d.is_empty().unwrap());
    let room = d.room().unwrap();
    assert!(room.bytes > 0 && room.fits(0, 1));
    assert!(
        room.inodes.is_some_and(|free| free > 0),
        "a file system that counts its inodes says how many are left"
    );
    fs::write(dir.path().join("x"), b"x").unwrap();
    assert!(!d.is_empty().unwrap());
}

#[test]
fn every_error_says_in_a_few_words_what_stopped_the_restore() {
    use sysdeck_backup_repo::RepoError;
    let all = [
        RestoreError::NotFound,
        RestoreError::Changed,
        RestoreError::TooMany,
        RestoreError::TooDeep,
        RestoreError::NoSpace,
        RestoreError::NotEmpty,
        RestoreError::Duplicate,
        RestoreError::Source(RepoError::Corrupt),
        RestoreError::Io,
    ];
    let said: Vec<String> = all.iter().map(ToString::to_string).collect();
    for text in &said {
        assert!(text.len() > 10 && text.len() < 60, "{text}");
    }
    let mut unique = said.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), all.len(), "each is told apart");
    assert_eq!(
        RestoreError::from(RepoError::NotFound),
        RestoreError::NotFound
    );
    assert_eq!(
        RestoreError::from(RepoError::Changed),
        RestoreError::Changed
    );
    assert_eq!(
        RestoreError::from(RepoError::Busy),
        RestoreError::Source(RepoError::Busy)
    );
}
