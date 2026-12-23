#![allow(clippy::unwrap_used)]

use super::*;
use crate::memory::MemoryFilesystem;

pub(super) const HOME: &str = "/home/u";

pub(super) fn home() -> MemoryFilesystem {
    MemoryFilesystem::new(HOME)
}

fn run(fs: &MemoryFilesystem) -> Index {
    scan(fs, Path::new(HOME), 100).unwrap()
}

pub(super) fn paths(index: &Index) -> Vec<&str> {
    index.entries.iter().map(|e| e.path.as_str()).collect()
}

fn sorted(index: &Index) -> Vec<String> {
    let mut paths: Vec<_> = index.entries.iter().map(|e| e.path.clone()).collect();
    paths.sort();
    paths
}

#[test]
fn every_name_is_found_with_what_it_is_and_in_a_fixed_order() {
    let fs = home()
        .file("/home/u/notes.md")
        .file("/home/u/Documents/a.txt")
        .file("/home/u/Documents/b/c.txt");
    let index = run(&fs);
    assert_eq!(
        paths(&index),
        [
            "Documents",
            "notes.md",
            "Documents/a.txt",
            "Documents/b",
            "Documents/b/c.txt"
        ]
    );
    let kinds: Vec<_> = index.entries.iter().map(|e| e.kind).collect();
    assert_eq!(
        kinds,
        [
            Kind::Directory,
            Kind::File,
            Kind::File,
            Kind::Directory,
            Kind::File
        ]
    );
    assert_eq!(index.scanned_at, 100);
    assert!(!index.partial);
    assert_eq!(index.skipped, 0);
    assert_eq!(run(&fs), index, "the same tree makes the same index");
}

#[test]
fn an_empty_home_is_an_index_with_nothing_in_it() {
    let index = run(&home());
    assert_eq!(
        index,
        Index {
            scanned_at: 100,
            ..Index::default()
        }
    );
}

#[test]
fn the_home_that_cannot_be_looked_at_is_an_error() {
    let missing = scan(&MemoryFilesystem::new("/other"), Path::new(HOME), 1);
    assert_eq!(missing, Err(Error::Missing));
    let denied = scan(&home().without_device(HOME), Path::new(HOME), 1);
    assert_eq!(denied, Err(Error::Io(std::io::ErrorKind::PermissionDenied)));
}

#[test]
fn a_home_that_cannot_be_read_is_an_error_and_not_an_empty_index_with_one_skipped() {
    let unreadable = scan(&home().unreadable(HOME), Path::new(HOME), 1);
    assert_eq!(
        unreadable,
        Err(Error::Io(std::io::ErrorKind::PermissionDenied))
    );
    // Not a directory: the home is a file.
    let a_file = MemoryFilesystem::new("/x").file(HOME);
    assert_eq!(
        scan(&a_file, Path::new(HOME), 1),
        Err(Error::Io(std::io::ErrorKind::NotADirectory))
    );
    // A directory inside that cannot be read is only skipped.
    let inside = home().file("/home/u/ok").unreadable("/home/u/secret");
    assert_eq!(scan(&inside, Path::new(HOME), 1).map(|i| i.skipped), Ok(1));
}

#[test]
fn a_link_is_listed_and_never_followed_and_is_not_skipped() {
    let fs = home()
        .link("/home/u/to-docs")
        .file("/home/u/Documents/a.txt");
    let index = run(&fs);
    assert_eq!(sorted(&index), ["Documents", "Documents/a.txt", "to-docs"]);
    let link = index.entries.iter().find(|e| e.path == "to-docs").unwrap();
    assert_eq!(link.kind, Kind::Other);
    assert_eq!(index.skipped, 0);
}

#[test]
fn the_places_that_are_left_out_are_not_listed_or_entered_or_skipped() {
    let fs = home()
        .file("/home/u/keep.txt")
        .file("/home/u/.cache/big.bin")
        .file("/home/u/web/node_modules/x/index.js")
        .file("/home/u/project/Cargo.toml")
        .file("/home/u/project/target/debug/app")
        .file("/home/u/project/src/main.rs")
        .file("/home/u/repo/.git/objects/ab/cd")
        .file("/home/u/repo/.git/HEAD")
        .file("/home/u/.cargo/registry/crate")
        .file("/home/u/.cargo/bin/tool");
    let index = run(&fs);
    assert_eq!(
        sorted(&index),
        [
            ".cargo",
            ".cargo/bin",
            ".cargo/bin/tool",
            "keep.txt",
            "project",
            "project/Cargo.toml",
            "project/src",
            "project/src/main.rs",
            "repo",
            "repo/.git",
            "repo/.git/HEAD",
            "web",
        ]
    );
    assert_eq!(index.skipped, 0);
}

#[test]
fn a_folder_called_target_is_kept_unless_a_rust_project_is_beside_it() {
    let fs = home()
        .file("/home/u/docs/target/goal.txt")
        .file("/home/u/lib/Cargo.toml")
        .directory("/home/u/lib/target")
        .directory("/home/u/odd/Cargo.toml")
        .file("/home/u/odd/target/x");
    let index = run(&fs);
    let all = sorted(&index);
    assert!(all.contains(&"docs/target/goal.txt".to_owned()));
    assert!(!all.contains(&"lib/target".to_owned()));
    // A directory that is called Cargo.toml is not a manifest.
    assert!(all.contains(&"odd/target/x".to_owned()));
}

#[test]
fn another_file_system_is_listed_and_not_entered_and_not_skipped() {
    let fs = home()
        .file("/home/u/a.txt")
        .mount("/home/u/mnt", 9)
        .file("/home/u/mnt/inside.txt")
        .directory("/home/u/mnt/deeper");
    let index = run(&fs);
    assert_eq!(sorted(&index), ["a.txt", "mnt"]);
    assert_eq!(index.skipped, 0);
    assert!(!index.partial);
}

#[test]
fn a_directory_that_cannot_be_read_is_listed_and_counted() {
    let fs = home()
        .file("/home/u/ok.txt")
        .unreadable("/home/u/secret")
        .unreadable("/home/u/ok/x");
    let index = run(&fs);
    assert_eq!(sorted(&index), ["ok", "ok.txt", "ok/x", "secret"]);
    assert_eq!(index.skipped, 2);
    assert!(!index.partial);
}

#[test]
fn a_directory_whose_file_system_cannot_be_asked_is_listed_and_counted_and_not_entered() {
    let fs = home()
        .file("/home/u/a/inside.txt")
        .without_device("/home/u/a")
        .file("/home/u/b/ok.txt");
    let index = run(&fs);
    assert_eq!(sorted(&index), ["a", "b", "b/ok.txt"]);
    assert_eq!(index.skipped, 1);
}

#[test]
fn names_that_the_file_system_could_not_give_are_counted() {
    let fs = home().file("/home/u/ok").with_broken_entries("/home/u", 2);
    let index = run(&fs);
    assert_eq!(paths(&index), ["ok"]);
    assert_eq!(index.skipped, 2);
}

#[test]
fn a_name_that_is_not_text_is_counted_and_not_listed() {
    let fs = home()
        .file("/home/u/ok.txt")
        .file_named("/home/u", &[b'b', 0xff, b'd'])
        .file_named("/home/u", &[0xc3]);
    let index = run(&fs);
    assert_eq!(paths(&index), ["ok.txt"]);
    assert_eq!(index.skipped, 2);
}

#[test]
fn a_path_that_is_too_long_is_counted_and_what_is_under_it_is_never_reached() {
    let name = "d".repeat(200);
    let mut path = String::from(HOME);
    let mut fs = home();
    for _ in 0..25 {
        path = format!("{path}/{name}");
        fs = fs.directory(&path);
    }
    fs = fs.file(&format!("{path}/leaf.txt"));
    let index = run(&fs);
    // 20 of 200 and their slashes fit in 4096 bytes; the 21st does not.
    assert_eq!(index.entries.len(), 20);
    assert!(index.entries.iter().all(|e| e.path.len() <= 4096));
    assert_eq!(index.skipped, 1);
    assert!(index.entries.iter().all(|e| e.kind == Kind::Directory));
}

#[test]
fn a_name_that_alone_is_too_long_is_counted() {
    let fs = home()
        .file("/home/u/ok")
        .file(&format!("/home/u/{}", "x".repeat(4100)));
    let index = run(&fs);
    assert_eq!(paths(&index), ["ok"]);
    assert_eq!(index.skipped, 1);
}

#[test]
fn what_is_found_can_be_written_and_read_back() {
    let fs = home()
        .file("/home/u/日本/ñandú.txt")
        .file("/home/u/a b/c d")
        .link("/home/u/l");
    let index = run(&fs);
    assert_eq!(crate::decode(&crate::encode(&index).unwrap()), Ok(index));
}
