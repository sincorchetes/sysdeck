#![allow(clippy::unwrap_used)]

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};

use sysdeck_testutil::TempDir;

use super::*;
use crate::model::{Entry, Kind};

fn sample() -> Index {
    Index {
        scanned_at: 42,
        partial: true,
        skipped: 3,
        entries: vec![
            Entry {
                kind: Kind::Directory,
                path: "a".into(),
            },
            Entry {
                kind: Kind::File,
                path: "a/b.txt".into(),
            },
        ],
    }
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn what_is_written_is_read_back_and_only_the_index_is_left() {
    let home = TempDir::new("finder-store");
    let folder = home.path().join("state").join("finder");
    write_atomic(&folder, &sample()).unwrap();
    assert_eq!(load(&folder.join(FILE_NAME)), Ok(sample()));
    assert_eq!(names(&folder), [FILE_NAME]);
}

#[test]
fn the_folder_and_the_file_are_only_the_users() {
    let home = TempDir::new("finder-store");
    let folder = home.path().join("finder");
    write_atomic(&folder, &sample()).unwrap();
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&folder), 0o700);
    assert_eq!(mode(&folder.join(FILE_NAME)), 0o600);
}

#[test]
fn a_new_index_replaces_the_old_one_whole() {
    let home = TempDir::new("finder-store");
    let folder = home.path().join("finder");
    write_atomic(&folder, &sample()).unwrap();
    let other = Index {
        scanned_at: 99,
        ..Index::default()
    };
    write_atomic(&folder, &other).unwrap();
    assert_eq!(load(&folder.join(FILE_NAME)), Ok(other));
    assert_eq!(names(&folder), [FILE_NAME]);
}

#[test]
fn an_index_that_cannot_be_read_back_leaves_nothing_and_keeps_the_old_one() {
    let home = TempDir::new("finder-store");
    let folder = home.path().join("finder");
    write_atomic(&folder, &sample()).unwrap();
    let bad = Index {
        entries: vec![Entry {
            kind: Kind::File,
            path: "/abs".into(),
        }],
        ..Index::default()
    };
    assert_eq!(write_atomic(&folder, &bad), Err(Error::BadPath { at: 0 }));
    assert_eq!(load(&folder.join(FILE_NAME)), Ok(sample()));
    assert_eq!(names(&folder), [FILE_NAME]);
}

#[test]
fn a_write_that_fails_leaves_no_temporary_file() {
    let home = TempDir::new("finder-store");
    let folder = home.path().join("finder");
    write_atomic(&folder, &sample()).unwrap();
    // A folder where the index goes: the rename fails after the file was written.
    fs::remove_file(folder.join(FILE_NAME)).unwrap();
    fs::create_dir(folder.join(FILE_NAME)).unwrap();
    fs::write(folder.join(FILE_NAME).join("x"), "x").unwrap();
    assert!(write_atomic(&folder, &sample()).is_err());
    assert_eq!(names(&folder), [FILE_NAME]);
}

#[test]
fn a_leftover_temporary_with_the_same_number_does_not_stop_a_pass() {
    let home = TempDir::new("finder-store");
    let folder = home.path().join("finder");
    fs::create_dir_all(&folder).unwrap();
    let stale = folder.join(format!(".{FILE_NAME}.{}.tmp", std::process::id()));
    fs::write(&stale, "left by a pass that was killed").unwrap();
    write_atomic(&folder, &sample()).unwrap();
    assert_eq!(names(&folder), [FILE_NAME]);
}

#[test]
fn a_folder_that_cannot_be_made_is_an_error() {
    let home = TempDir::new("finder-store");
    let file = home.path().join("a-file");
    fs::write(&file, "x").unwrap();
    assert!(matches!(
        write_atomic(&file.join("finder"), &sample()),
        Err(Error::Io(_))
    ));
}

#[test]
fn no_index_is_missing_and_not_an_io_error() {
    let home = TempDir::new("finder-store");
    assert_eq!(load(&home.path().join("nothing")), Err(Error::Missing));
}

#[test]
fn only_a_regular_file_is_opened() {
    let home = TempDir::new("finder-store");
    let folder = home.path().join("finder");
    write_atomic(&folder, &sample()).unwrap();
    assert_eq!(load(&folder), Err(Error::NotAFile));
    let link = home.path().join("link");
    symlink(folder.join(FILE_NAME), &link).unwrap();
    assert_eq!(load(&link), Err(Error::NotAFile));
}

#[test]
fn a_file_longer_than_the_limit_is_refused_by_its_size_and_not_read() {
    let home = TempDir::new("finder-store");
    let path = home.path().join("big");
    let file = File::create(&path).unwrap();
    file.set_len(MAX_FILE_BYTES + 1).unwrap();
    assert_eq!(load(&path), Err(Error::TooBig));
}

#[test]
fn a_file_that_is_not_an_index_is_an_error_that_says_how() {
    let home = TempDir::new("finder-store");
    let path = home.path().join("index");
    fs::write(&path, "plain text, not an index at all").unwrap();
    assert_eq!(load(&path), Err(Error::BadMagic));
    fs::write(&path, "").unwrap();
    assert_eq!(load(&path), Err(Error::Truncated));
}

#[test]
fn an_error_of_the_file_system_keeps_what_it_said() {
    let denied = Error::from(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
    assert_eq!(denied, Error::Io(std::io::ErrorKind::PermissionDenied));
    let gone = Error::from(std::io::Error::from(std::io::ErrorKind::NotFound));
    assert_eq!(gone, Error::Missing);
}

#[test]
fn every_error_says_something_of_its_own() {
    let all = [
        Error::Io(std::io::ErrorKind::Other),
        Error::Missing,
        Error::NotAFile,
        Error::TooBig,
        Error::BadMagic,
        Error::UnknownVersion(9),
        Error::BadFlags,
        Error::TooManyEntries,
        Error::Truncated,
        Error::BadKind { at: 4 },
        Error::BadPath { at: 5 },
        Error::TrailingBytes,
    ];
    let mut said: Vec<_> = all.iter().map(ToString::to_string).collect();
    assert!(said.iter().all(|text| !text.is_empty()));
    said.sort();
    said.dedup();
    assert_eq!(said.len(), all.len());
    assert!(Error::UnknownVersion(9).to_string().contains('9'));
    assert!(Error::BadKind { at: 4 }.to_string().contains('4'));
    assert!(Error::BadPath { at: 5 }.to_string().contains('5'));
}

#[test]
fn the_read_goes_one_byte_past_the_limit_to_tell_a_long_file_from_one_that_fits() {
    assert_eq!(READ_LIMIT - MAX_FILE_BYTES, 1);
    assert!(fits_in_file(MAX_FILE_BYTES));
    assert!(!fits_in_file(READ_LIMIT));
}

#[test]
fn the_file_is_the_bytes_that_encode_gives_also_when_it_is_longer_than_the_buffer() {
    let home = TempDir::new("finder-store");
    let folder = home.path().join("finder");
    let big = Index {
        scanned_at: 9,
        partial: false,
        skipped: 1,
        entries: (0..10_000)
            .map(|n| Entry {
                kind: Kind::File,
                path: format!("dir{}/file-number-{n}.txt", n % 17),
            })
            .collect(),
    };
    write_atomic(&folder, &big).unwrap();
    let on_disk = fs::read(folder.join(FILE_NAME)).unwrap();
    assert!(on_disk.len() > WRITE_BUFFER * 4);
    assert_eq!(on_disk, crate::encode(&big).unwrap());
    assert_eq!(load(&folder.join(FILE_NAME)), Ok(big));
}

#[test]
fn the_write_buffer_is_a_few_pages_and_not_the_whole_index() {
    assert!((4096..=1 << 20).contains(&WRITE_BUFFER));
}
