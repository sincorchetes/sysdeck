#![allow(clippy::unwrap_used)]

use std::path::Path;

use super::tests::{HOME, home, paths};
use super::*;
use crate::memory::MemoryFilesystem;

#[test]
fn a_bound_that_is_reached_makes_the_index_partial_and_exactly_at_the_bound_it_is_not() {
    let fs = home()
        .file("/home/u/a")
        .file("/home/u/b")
        .file("/home/u/c")
        .file("/home/u/d");
    let with = |max_entries| scan_with(&fs, Path::new(HOME), 1, Limits { max_entries }).unwrap();
    let five = with(5);
    assert_eq!((five.entries.len(), five.partial), (4, false));
    let four = with(4);
    assert_eq!((four.entries.len(), four.partial), (4, false));
    let three = with(3);
    assert_eq!((three.entries.len(), three.partial), (3, true));
    let zero = with(0);
    assert_eq!((zero.entries.len(), zero.partial), (0, true));
}

#[test]
fn a_bound_that_is_reached_in_the_middle_of_a_tree_stops_before_the_rest_is_read() {
    let fs = home()
        .file("/home/u/a/1")
        .file("/home/u/a/2")
        .file("/home/u/b/1")
        .file("/home/u/b/2");
    let index = scan_with(&fs, Path::new(HOME), 1, Limits { max_entries: 4 }).unwrap();
    assert_eq!(paths(&index), ["a", "b", "a/1", "a/2"]);
    assert!(index.partial);
}

#[test]
fn a_directory_with_more_names_than_the_room_is_cut_and_says_so() {
    let mut fs = home();
    for n in 0..6 {
        fs = fs.file(&format!("/home/u/f{n}"));
    }
    let index = scan_with(&fs, Path::new(HOME), 1, Limits { max_entries: 4 }).unwrap();
    assert_eq!(index.entries.len(), 4);
    assert!(index.partial);
}

#[test]
fn the_default_bound_is_the_one_of_the_index() {
    assert_eq!(Limits::default().max_entries, MAX_ENTRIES);
}

/// A file system that says what limit it was asked for each directory.
struct Recording {
    inner: MemoryFilesystem,
    limits: std::cell::RefCell<Vec<usize>>,
}

impl Filesystem for Recording {
    fn entries(&self, directory: &Path, limit: usize) -> std::io::Result<crate::fs::Listing> {
        self.limits.borrow_mut().push(limit);
        self.inner.entries(directory, limit)
    }

    fn device(&self, path: &Path) -> std::io::Result<u64> {
        self.inner.device(path)
    }
}

#[test]
fn each_directory_is_given_as_its_limit_the_room_that_is_left() {
    let fs = Recording {
        inner: home()
            .file("/home/u/a/1")
            .file("/home/u/a/2")
            .file("/home/u/b/1"),
        limits: std::cell::RefCell::new(Vec::new()),
    };
    let index = scan_with(&fs, Path::new(HOME), 1, Limits { max_entries: 10 }).unwrap();
    assert_eq!(index.entries.len(), 5);
    // The home has 2 names and room for 10; then `a` has room for 8 and `b` for 6.
    assert_eq!(*fs.limits.borrow(), [10, 8, 6]);
}
