//! The folders of the tools: what a list may be, and which folder a tool is taken from.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::{Path, PathBuf};

use sysdeck_backup_proc::{MOST_FOLDERS, ToolDirs};
use sysdeck_testutil::TempDir;

fn touch(folder: &Path, name: &str) -> PathBuf {
    fs::create_dir_all(folder).unwrap();
    let path = folder.join(name);
    fs::write(&path, "").unwrap();
    path
}

#[test]
fn a_list_keeps_its_order_and_a_single_folder_is_a_list() {
    let two = ToolDirs::parse("/usr/sbin:/usr/bin").unwrap();
    assert_eq!(two.path_env(), PathBuf::from("/usr/sbin:/usr/bin"));
    let one = ToolDirs::parse("/b").unwrap();
    assert_eq!(one, ToolDirs::one(Path::new("/b")));
    assert_eq!(one.path_env(), PathBuf::from("/b"));
}

#[test]
fn an_empty_part_a_relative_folder_a_repeat_or_too_many_are_refused() {
    for bad in [
        "", ":", ":/a", "/a:", "/a::/b", "bin", "/a:bin", "./a", "/a:/a", "/a:/b:/a",
    ] {
        assert!(ToolDirs::parse(bad).is_err(), "{bad:?}");
    }
    let most: Vec<String> = (0..MOST_FOLDERS).map(|n| format!("/d{n}")).collect();
    assert!(ToolDirs::parse(&most.join(":")).is_ok());
    let over: Vec<String> = (0..=MOST_FOLDERS).map(|n| format!("/d{n}")).collect();
    assert!(ToolDirs::parse(&over.join(":")).is_err());
}

#[test]
fn each_reason_names_what_is_wrong() {
    assert!(ToolDirs::parse("/a::/b").unwrap_err().contains("empty"));
    assert!(ToolDirs::parse("a").unwrap_err().contains("absolute"));
    assert!(ToolDirs::parse("/a:/a").unwrap_err().contains("twice"));
    let over: Vec<String> = (0..=MOST_FOLDERS).map(|n| format!("/d{n}")).collect();
    assert!(
        ToolDirs::parse(&over.join(":"))
            .unwrap_err()
            .contains("many")
    );
}

#[test]
fn a_tool_is_the_one_of_the_first_folder_that_has_it() {
    let dir = TempDir::new("tooldirs-first");
    let (sbin, bin) = (dir.path().join("sbin"), dir.path().join("bin"));
    let lvs = touch(&sbin, "lvs");
    let mount = touch(&bin, "mount");
    let both_in_bin = touch(&bin, "both");
    let both_in_sbin = touch(&sbin, "both");
    let dirs = ToolDirs::parse(&format!("{}:{}", sbin.display(), bin.display())).unwrap();
    assert_eq!(dirs.find("lvs"), lvs);
    assert_eq!(dirs.find("mount"), mount);
    assert_eq!(dirs.find("both"), both_in_sbin);
    assert_ne!(dirs.find("both"), both_in_bin);
}

#[test]
fn a_tool_that_is_in_none_is_looked_for_in_the_first_and_a_folder_is_not_a_tool() {
    let dir = TempDir::new("tooldirs-none");
    let (first, second) = (dir.path().join("first"), dir.path().join("second"));
    fs::create_dir_all(first.join("tool")).unwrap();
    let real = touch(&second, "tool");
    fs::create_dir_all(&first).unwrap();
    let dirs = ToolDirs::parse(&format!("{}:{}", first.display(), second.display())).unwrap();
    assert_eq!(
        dirs.find("tool"),
        real,
        "a folder of that name is not the tool"
    );
    assert_eq!(dirs.find("absent"), first.join("absent"));
}
