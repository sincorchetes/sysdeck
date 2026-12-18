use std::{
    fs,
    os::unix::{fs::PermissionsExt, net::UnixListener},
    path::Path,
};

use super::*;
use crate::scratch::Scratch;

fn entry<'a>(listing: &'a Listing, name: &str) -> &'a Entry {
    listing.entries.iter().find(|e| e.name == name).expect(name)
}

fn listed(path: &Path) -> Listing {
    Disk::default().list(path).unwrap()
}

#[test]
fn files_folders_and_their_sizes_and_modes_are_listed() {
    let dir = Scratch::new();
    fs::write(dir.path("a.txt"), "hello").unwrap();
    fs::create_dir(dir.path("sub")).unwrap();
    fs::set_permissions(dir.path("a.txt"), fs::Permissions::from_mode(0o640)).unwrap();
    let listing = listed(dir.root());
    assert!(!listing.truncated);
    let file = entry(&listing, "a.txt");
    assert_eq!((file.kind, file.size, file.mode), (Kind::File, 5, 0o640));
    assert!(file.age.is_some());
    let sub = entry(&listing, "sub");
    assert_eq!((sub.kind, sub.size), (Kind::Dir, 0));
}

#[test]
fn what_is_listed_is_pinned_and_a_swap_after_the_listing_is_refused_by_the_disk() {
    let dir = Scratch::new();
    fs::write(dir.path("a.txt"), "listed").unwrap();
    let listing = listed(dir.root());
    let chosen = |name: &str| ops::Pinned {
        name: name.to_owned(),
        pin: entry(&listing, name).pin,
    };
    assert!(entry(&listing, "a.txt").pin.is_some());
    // The same name is another file by the time the user says yes.
    fs::write(dir.path("swap"), "another").unwrap();
    fs::rename(dir.path("swap"), dir.path("a.txt")).unwrap();
    let operation = Operation::Remove {
        folder: dir.root().to_path_buf(),
        targets: vec![chosen("a.txt")],
    };
    let report = Disk::default().operate(&operation).unwrap();
    assert_eq!((report.done, report.failed), (0, 1));
    assert_eq!(fs::read_to_string(dir.path("a.txt")).unwrap(), "another");
}

#[test]
fn a_link_says_where_it_leads_and_a_broken_one_says_so() {
    let dir = Scratch::new();
    fs::create_dir(dir.path("real")).unwrap();
    fs::write(dir.path("file"), "x").unwrap();
    std::os::unix::fs::symlink(dir.path("real"), dir.path("to-dir")).unwrap();
    std::os::unix::fs::symlink(dir.path("file"), dir.path("to-file")).unwrap();
    std::os::unix::fs::symlink(dir.path("nowhere"), dir.path("broken")).unwrap();
    let listing = listed(dir.root());
    assert_eq!(entry(&listing, "to-dir").kind, Kind::Symlink(Target::Dir));
    assert_eq!(entry(&listing, "to-file").kind, Kind::Symlink(Target::File));
    assert_eq!(
        entry(&listing, "broken").kind,
        Kind::Symlink(Target::Broken)
    );
}

#[test]
fn a_link_that_loops_on_itself_is_broken_and_nothing_hangs() {
    let dir = Scratch::new();
    std::os::unix::fs::symlink(dir.path("b"), dir.path("a")).unwrap();
    std::os::unix::fs::symlink(dir.path("a"), dir.path("b")).unwrap();
    let listing = listed(dir.root());
    assert_eq!(entry(&listing, "a").kind, Kind::Symlink(Target::Broken));
}

#[test]
fn a_socket_is_something_that_is_never_opened() {
    let dir = Scratch::new();
    let _listener = UnixListener::bind(dir.path("sock")).unwrap();
    let listing = listed(dir.root());
    assert_eq!(entry(&listing, "sock").kind, Kind::Other);
    let shown = Disk::default()
        .preview(&dir.path("sock"), Kind::Other)
        .unwrap();
    assert_eq!(shown, Preview::Special);
}

#[test]
fn names_with_control_characters_are_cleaned() {
    let dir = Scratch::new();
    fs::write(dir.path("a\u{1b}[31mb"), "x").unwrap();
    let listing = listed(dir.root());
    assert_eq!(listing.entries[0].name, "a?[31mb");
}

#[test]
fn a_folder_with_more_than_the_limit_is_cut_and_says_so() {
    let dir = Scratch::new();
    for n in 0..8 {
        fs::write(dir.path(&format!("f{n}")), "").unwrap();
    }
    let listing = Disk::limited(5).list(dir.root()).unwrap();
    assert_eq!((listing.entries.len(), listing.truncated), (5, true));
    let exact = Disk::limited(8).list(dir.root()).unwrap();
    assert_eq!((exact.entries.len(), exact.truncated), (8, false));
}

#[test]
fn a_folder_that_does_not_exist_or_is_a_file_is_an_error_and_not_a_panic() {
    let dir = Scratch::new();
    assert!(Disk::default().list(&dir.path("nope")).is_err());
    fs::write(dir.path("f"), "x").unwrap();
    assert!(Disk::default().list(&dir.path("f")).is_err());
}

#[test]
fn a_folder_that_cannot_be_read_is_an_error() {
    let dir = Scratch::new();
    let locked = dir.path("locked");
    fs::create_dir(&locked).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let result = Disk::default().list(&locked);
    match result {
        // The user that owns everything and is not stopped by modes (root) can read it anyway.
        Ok(_) => assert!(fs::read_dir(&locked).is_ok()),
        Err(error) => assert_eq!(error.kind(), io::ErrorKind::PermissionDenied),
    }
}

#[test]
fn the_preview_of_a_folder_is_its_listing_and_of_a_text_file_its_first_lines() {
    let dir = Scratch::new();
    fs::write(dir.path("a.txt"), "one\ntwo\n").unwrap();
    let disk = Disk::default();
    let Preview::Folder(listing) = disk.preview(dir.root(), Kind::Dir).unwrap() else {
        panic!("a folder");
    };
    assert_eq!(listing.entries.len(), 1);
    let shown = disk.preview(&dir.path("a.txt"), Kind::File).unwrap();
    assert_eq!(
        shown,
        Preview::Text {
            lines: vec!["one".into(), "two".into()],
            more: false
        }
    );
}

#[test]
fn a_file_bigger_than_what_is_read_says_there_is_more_and_a_binary_one_says_its_size() {
    let dir = Scratch::new();
    fs::write(dir.path("big.txt"), "x\n".repeat(MAX_BYTES)).unwrap();
    fs::write(dir.path("bin"), [0_u8, 1, 2, 3, 4]).unwrap();
    let disk = Disk::default();
    let Preview::Text { more, .. } = disk.preview(&dir.path("big.txt"), Kind::File).unwrap() else {
        panic!("text");
    };
    assert!(more);
    assert_eq!(
        disk.preview(&dir.path("bin"), Kind::File).unwrap(),
        Preview::Binary(5)
    );
}

#[test]
fn a_link_is_previewed_as_what_it_leads_to_and_a_broken_one_as_broken() {
    let dir = Scratch::new();
    fs::write(dir.path("a.txt"), "hi").unwrap();
    std::os::unix::fs::symlink(dir.path("a.txt"), dir.path("l")).unwrap();
    let disk = Disk::default();
    let shown = disk
        .preview(&dir.path("l"), Kind::Symlink(Target::File))
        .unwrap();
    assert!(matches!(shown, Preview::Text { .. }));
    let broken = disk
        .preview(&dir.path("x"), Kind::Symlink(Target::Broken))
        .unwrap();
    assert_eq!(broken, Preview::Broken);
}

#[test]
fn a_file_that_cannot_be_read_is_an_error() {
    let dir = Scratch::new();
    assert!(
        Disk::default()
            .preview(&dir.path("gone"), Kind::File)
            .is_err()
    );
}

#[test]
fn a_device_that_never_ends_is_not_read() {
    let shown = Disk::default()
        .preview(Path::new("/dev/zero"), Kind::File)
        .unwrap();
    assert_eq!(shown, Preview::Special, "it is not a regular file");
}
