#![allow(clippy::unwrap_used)]

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;

use super::*;

fn names(listing: &Listing) -> Vec<String> {
    let mut names: Vec<_> = listing
        .found
        .iter()
        .map(|found| found.name.to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_directory_lists_its_own_names_and_what_each_is() {
    let fs = MemoryFilesystem::new("/h")
        .file("/h/a.txt")
        .directory("/h/d")
        .file("/h/d/deeper.txt")
        .link("/h/l");
    let listing = fs.entries(Path::new("/h"), 100).unwrap();
    assert_eq!(names(&listing), ["a.txt", "d", "l"]);
    let kind = |name: &str| {
        listing
            .found
            .iter()
            .find(|found| found.name == name)
            .map(|found| found.kind)
    };
    assert_eq!(kind("a.txt"), Some(Kind::File));
    assert_eq!(kind("d"), Some(Kind::Directory));
    assert_eq!(kind("l"), Some(Kind::Other));
    assert!(!listing.cut);
    assert_eq!(listing.unreadable, 0);
}

#[test]
fn the_parents_that_were_not_made_are_made() {
    let fs = MemoryFilesystem::new("/h").file("/h/a/b/c.txt");
    assert_eq!(names(&fs.entries(Path::new("/h"), 9).unwrap()), ["a"]);
    assert_eq!(names(&fs.entries(Path::new("/h/a"), 9).unwrap()), ["b"]);
    assert_eq!(
        names(&fs.entries(Path::new("/h/a/b"), 9).unwrap()),
        ["c.txt"]
    );
}

#[test]
fn a_listing_is_cut_at_the_limit_and_says_so() {
    let fs = MemoryFilesystem::new("/h")
        .file("/h/1")
        .file("/h/2")
        .file("/h/3");
    let cut = fs.entries(Path::new("/h"), 2).unwrap();
    assert_eq!(cut.found.len(), 2);
    assert!(cut.cut);
    let exact = fs.entries(Path::new("/h"), 3).unwrap();
    assert_eq!(exact.found.len(), 3);
    assert!(!exact.cut);
    let none = fs.entries(Path::new("/h"), 0).unwrap();
    assert!(none.found.is_empty() && none.cut);
}

#[test]
fn what_cannot_be_read_is_an_error_of_the_kind_the_disk_gives() {
    let fs = MemoryFilesystem::new("/h")
        .unreadable("/h/secret")
        .file("/h/f");
    let kind = |path: &str| fs.entries(Path::new(path), 9).unwrap_err().kind();
    assert_eq!(kind("/h/secret"), std::io::ErrorKind::PermissionDenied);
    assert_eq!(kind("/h/nothing"), std::io::ErrorKind::NotFound);
    assert_eq!(kind("/h/f"), std::io::ErrorKind::NotADirectory);
}

#[test]
fn broken_entries_are_counted_and_not_listed() {
    let fs = MemoryFilesystem::new("/h")
        .file("/h/ok")
        .with_broken_entries("/h", 3);
    let listing = fs.entries(Path::new("/h"), 9).unwrap();
    assert_eq!(listing.unreadable, 3);
    assert_eq!(names(&listing), ["ok"]);
}

#[test]
fn the_file_system_of_a_path_is_its_own_or_the_one_above() {
    let fs = MemoryFilesystem::new("/h")
        .directory("/h/a")
        .mount("/h/mnt", 7)
        .file("/h/mnt/in.txt")
        .directory("/h/mnt/sub")
        .file("/h/a/f");
    let device = |path: &str| fs.device(Path::new(path)).unwrap();
    assert_eq!(device("/h"), 1);
    assert_eq!(device("/h/a"), 1);
    assert_eq!(device("/h/a/f"), 1);
    assert_eq!(device("/h/mnt"), 7);
    assert_eq!(device("/h/mnt/in.txt"), 7);
    assert_eq!(device("/h/mnt/sub"), 7);
    assert_eq!(
        fs.device(Path::new("/h/zzz")).unwrap_err().kind(),
        std::io::ErrorKind::NotFound
    );
}

#[test]
fn a_path_can_refuse_to_say_its_file_system() {
    let fs = MemoryFilesystem::new("/h")
        .directory("/h/a")
        .without_device("/h/a");
    assert_eq!(
        fs.device(Path::new("/h/a")).unwrap_err().kind(),
        std::io::ErrorKind::PermissionDenied
    );
    assert_eq!(fs.device(Path::new("/h")).unwrap(), 1);
}

#[test]
fn a_name_may_be_bytes_that_are_not_text() {
    let bad = [b'a', 0xff, b'b'];
    let fs = MemoryFilesystem::new("/h").file_named("/h", &bad);
    let listing = fs.entries(Path::new("/h"), 9).unwrap();
    assert_eq!(listing.found.len(), 1);
    assert_eq!(listing.found[0].name, OsStr::from_bytes(&bad));
    assert!(listing.found[0].name.to_str().is_none());
}
