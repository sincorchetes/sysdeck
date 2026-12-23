//! The walk over a tree that is really on disk: links that make a loop, a directory that cannot be
//! read, names that are not text, and what is left out.

#![allow(clippy::unwrap_used)]

use std::ffi::OsStr;
use std::fs::{self, Permissions};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use sysdeck_finder_index::{Index, Kind, Limits, RealFilesystem, scan, scan_with};
use sysdeck_testutil::TempDir;

fn paths(index: &Index) -> Vec<String> {
    let mut paths: Vec<_> = index.entries.iter().map(|e| e.path.clone()).collect();
    paths.sort();
    paths
}

fn make(home: &Path, file: &str) {
    let path = home.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, "x").unwrap();
}

/// The home of a test, as the program is given it: the real path.
fn home(dir: &TempDir) -> PathBuf {
    fs::canonicalize(dir.path()).unwrap()
}

/// Gives a folder its permissions back when the test ends, so that it can be taken away.
struct Restore(PathBuf);

impl Drop for Restore {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.0, Permissions::from_mode(0o755));
    }
}

#[test]
fn a_tree_is_found_with_what_each_is_and_what_is_left_out_is_not() {
    let dir = TempDir::new("finder-real");
    let home = home(&dir);
    make(&home, "notes.md");
    make(&home, "Documents/a.txt");
    make(&home, "Documents/deeper/b.txt");
    make(&home, ".cache/big.bin");
    make(&home, "web/node_modules/x/index.js");
    make(&home, "repo/.git/objects/ab/cd");
    make(&home, "repo/.git/HEAD");
    let index = scan(&RealFilesystem, &home, 7).unwrap();
    assert_eq!(
        paths(&index),
        [
            "Documents",
            "Documents/a.txt",
            "Documents/deeper",
            "Documents/deeper/b.txt",
            "notes.md",
            "repo",
            "repo/.git",
            "repo/.git/HEAD",
            "web",
        ]
    );
    let kind = |path: &str| {
        index
            .entries
            .iter()
            .find(|e| e.path == path)
            .map(|e| e.kind)
    };
    assert_eq!(kind("notes.md"), Some(Kind::File));
    assert_eq!(kind("Documents"), Some(Kind::Directory));
    assert_eq!(
        (index.scanned_at, index.partial, index.skipped),
        (7, false, 0)
    );
    assert_eq!(
        sysdeck_finder_index::decode(&sysdeck_finder_index::encode(&index).unwrap()),
        Ok(index)
    );
}

#[test]
fn links_that_make_a_loop_or_leave_the_home_are_listed_and_not_followed() {
    let dir = TempDir::new("finder-real");
    let home = home(&dir);
    make(&home, "a/f.txt");
    symlink(&home, home.join("a/up")).unwrap();
    symlink("/etc", home.join("etc-link")).unwrap();
    symlink("nowhere", home.join("broken")).unwrap();
    let index = scan(&RealFilesystem, &home, 1).unwrap();
    assert_eq!(
        paths(&index),
        ["a", "a/f.txt", "a/up", "broken", "etc-link"]
    );
    for link in ["a/up", "etc-link", "broken"] {
        let entry = index.entries.iter().find(|e| e.path == link).unwrap();
        assert_eq!(entry.kind, Kind::Other, "{link}");
    }
    assert_eq!(index.skipped, 0);
}

#[test]
fn a_directory_that_cannot_be_read_is_counted_and_the_rest_is_found() {
    let dir = TempDir::new("finder-real");
    let home = home(&dir);
    make(&home, "ok/f.txt");
    make(&home, "secret/hidden.txt");
    let _restore = Restore(home.join("secret"));
    fs::set_permissions(home.join("secret"), Permissions::from_mode(0o000)).unwrap();
    let index = scan(&RealFilesystem, &home, 1).unwrap();
    assert_eq!(paths(&index), ["ok", "ok/f.txt", "secret"]);
    assert_eq!(index.skipped, 1);
}

#[test]
fn a_name_that_is_not_text_is_counted_and_not_listed() {
    let dir = TempDir::new("finder-real");
    let home = home(&dir);
    make(&home, "fine.txt");
    fs::write(home.join(OsStr::from_bytes(&[b'b', 0xff, b'd'])), "x").unwrap();
    let index = scan(&RealFilesystem, &home, 1).unwrap();
    assert_eq!(paths(&index), ["fine.txt"]);
    assert_eq!(index.skipped, 1);
}

#[test]
fn a_directory_with_more_names_than_the_bound_is_cut_without_being_read_to_the_end() {
    let dir = TempDir::new("finder-real");
    let home = home(&dir);
    for n in 0..50 {
        make(&home, &format!("many/f{n:02}"));
    }
    let index = scan_with(&RealFilesystem, &home, 1, Limits { max_entries: 10 }).unwrap();
    assert_eq!(index.entries.len(), 10);
    assert!(index.partial);
}

#[test]
fn a_home_that_is_not_there_is_an_error_and_an_empty_one_is_an_index() {
    let dir = TempDir::new("finder-real");
    let home = home(&dir);
    assert_eq!(
        scan(&RealFilesystem, &home.join("nothing"), 1),
        Err(sysdeck_finder_index::Error::Missing)
    );
    let index = scan(&RealFilesystem, &home, 5).unwrap();
    assert_eq!(
        (index.entries.len(), index.partial, index.skipped),
        (0, false, 0)
    );
}
