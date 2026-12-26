#![allow(clippy::unwrap_used)]

use std::fs::{self, OpenOptions};
use std::path::PathBuf;

use super::tests::{CHILD, expected, in_a_child, refused};
use super::*;

const MANY: &str = "places_tests::a_process_writes_in_each_folder_it_was_left_and_nowhere_else";
const DEVICE: &str = "places_tests::a_device_can_be_written_and_nothing_can_be_made_next_to_it";

fn skipped(result: Result<Confined, Failed>) -> bool {
    match result {
        Ok(Confined::Not) => true,
        Ok(_) => false,
        Err(error) => panic!("{error}"),
    }
}

fn child_with_two_folders(root: PathBuf) {
    let (a, b, c) = (root.join("a"), root.join("b"), root.join("c"));
    if skipped(confine_places(&[Place::Folder(&a), Place::Folder(&c)])) {
        return println!("SKIPPED");
    }
    fs::write(a.join("x"), b"in").unwrap();
    fs::write(c.join("x"), b"in").unwrap();
    assert!(refused(fs::write(b.join("y"), b"out").unwrap_err()));
    assert_eq!(fs::read(b.join("keep")).unwrap(), b"kept");
    println!("CONFINED");
}

/// A device can be opened for writing; a file made next to it, or a file that was not named, cannot.
fn child_with_a_device(root: PathBuf) {
    let (a, b) = (root.join("a"), root.join("b"));
    fs::write(a.join("existing"), b"old").unwrap();
    let null = PathBuf::from("/dev/null");
    if skipped(confine_places(&[Place::Device(&null), Place::Device(&a)])) {
        return println!("SKIPPED");
    }
    OpenOptions::new().write(true).open(&null).unwrap();
    OpenOptions::new()
        .write(true)
        .open(a.join("existing"))
        .unwrap();
    assert!(refused(fs::File::create(a.join("new")).unwrap_err()));
    assert!(refused(fs::remove_file(a.join("existing")).unwrap_err()));
    assert!(refused(fs::create_dir(a.join("d")).unwrap_err()));
    assert!(refused(
        OpenOptions::new()
            .write(true)
            .open("/dev/zero")
            .unwrap_err()
    ));
    assert!(refused(fs::write(b.join("y"), b"out").unwrap_err()));
    println!("CONFINED");
}

#[test]
fn a_process_writes_in_each_folder_it_was_left_and_nowhere_else() {
    if let Some(root) = std::env::var_os(CHILD) {
        return child_with_two_folders(PathBuf::from(root));
    }
    assert!(in_a_child(MANY, "many").contains(expected()));
}

#[test]
fn a_device_can_be_written_and_nothing_can_be_made_next_to_it() {
    if let Some(root) = std::env::var_os(CHILD) {
        return child_with_a_device(PathBuf::from(root));
    }
    assert!(in_a_child(DEVICE, "device").contains(expected()));
}

#[test]
fn a_place_that_is_not_there_is_an_error_whichever_kind_it_is() {
    let gone = std::env::temp_dir().join("sysdeck-confine-places-not-there");
    assert!(confine_places(&[Place::Folder(&gone)]).is_err());
    assert!(confine_places(&[Place::Device(&gone)]).is_err());
    assert!(confine_places(&[Place::File(&gone)]).is_err());
}

const FILE: &str =
    "places_tests::a_file_can_be_rewritten_in_place_and_nothing_next_to_it_can_be_touched";

/// A file that was named can be written and cut short, as `write_all_at` and `set_len` do; nothing
/// is made, removed or put in its place beside it, and a file that was not named cannot be written.
fn child_with_a_file(root: PathBuf) {
    let (a, b) = (root.join("a"), root.join("b"));
    let (named, other) = (a.join("named"), a.join("other"));
    fs::write(&named, b"a long old text").unwrap();
    fs::write(&other, b"other").unwrap();
    if skipped(confine_places(&[Place::File(&named)])) {
        return println!("SKIPPED");
    }
    let file = OpenOptions::new().write(true).open(&named).unwrap();
    file.set_len(0).unwrap();
    fs::write(&named, b"new").unwrap();
    assert_eq!(fs::read(&named).unwrap(), b"new");
    assert!(refused(
        OpenOptions::new().write(true).open(&other).unwrap_err()
    ));
    assert!(refused(fs::File::create(a.join("made")).unwrap_err()));
    assert!(refused(fs::remove_file(&named).unwrap_err()));
    assert!(refused(fs::rename(&other, a.join("moved")).unwrap_err()));
    assert!(refused(fs::rename(&named, a.join("moved")).unwrap_err()));
    assert!(refused(fs::write(b.join("y"), b"out").unwrap_err()));
    println!("CONFINED");
}

#[test]
fn a_file_can_be_rewritten_in_place_and_nothing_next_to_it_can_be_touched() {
    if let Some(root) = std::env::var_os(CHILD) {
        return child_with_a_file(PathBuf::from(root));
    }
    assert!(in_a_child(FILE, "file").contains(expected()));
}

#[test]
fn a_folder_gives_every_write_and_a_device_only_writing_and_ioctl() {
    let path = std::path::Path::new("/x");
    assert_eq!(
        Place::Folder(path).rights(),
        AccessFs::from_write(ABI_ASKED)
    );
    assert_eq!(
        Place::Device(path).rights(),
        AccessFs::WriteFile | AccessFs::IoctlDev
    );
    assert_eq!(Place::Folder(path).path(), path);
    assert_eq!(Place::Device(path).path(), path);
    assert_eq!(
        Place::File(path).rights(),
        AccessFs::WriteFile | AccessFs::Truncate
    );
    assert_eq!(Place::File(path).path(), path);
}
