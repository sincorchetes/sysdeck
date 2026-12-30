#![allow(clippy::unwrap_used)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

/// A folder of its own in the temporary one, taken away when the test ends, however it ends.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("sysdeck-wm-policy-{}-{number}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    /// A file with this text and this mode, and who owns it (the one that runs the test).
    fn file(&self, text: &str, mode: u32) -> (PathBuf, u32) {
        let path = self.0.join("wm-policy.conf");
        fs::write(&path, text).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        let owner = fs::metadata(&path).unwrap().uid();
        (path, owner)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn with_no_policy_everything_is_on_and_a_policy_says_what_is_off() {
    assert_eq!(Policy::default(), Policy::parse("# nothing\n\n").unwrap());
    let policy =
        Policy::parse("clipboard-managers off\nscreen-capture on\nuser-programs off\n").unwrap();
    assert!(!policy.clipboard_managers && policy.screen_capture && !policy.user_programs);
    assert_eq!(
        Policy::parse("clipboard-managers off\nscreen-capture off\nuser-programs off\n").unwrap(),
        Policy::STRICT
    );
}

#[test]
fn the_last_line_about_a_policy_stands_and_every_mistake_is_told_with_its_line() {
    assert!(
        Policy::parse("screen-capture off\nscreen-capture on\n")
            .unwrap()
            .screen_capture
    );
    let found =
        Policy::parse("screen-capture maybe\nflying on\nscreen-capture\nuser-programs off now\n")
            .unwrap_err();
    let lines: Vec<usize> = found.iter().map(|problem| problem.line).collect();
    assert_eq!(lines, [1, 2, 3, 4]);
    assert!(Policy::parse(&format!("screen-capture {}\n", "o".repeat(MOST_LINE))).is_err());
}

#[test]
fn a_file_that_is_not_there_leaves_everything_on() {
    let folder = Folder::new();
    assert_eq!(load(&folder.0.join("missing"), ROOT), Policy::default());
}

#[test]
fn a_trusted_file_is_the_policy() {
    let folder = Folder::new();
    for mode in [0o600, 0o640, 0o644] {
        let (path, owner) = folder.file("screen-capture off\n", mode);
        let policy = load(&path, owner);
        assert!(
            !policy.screen_capture && policy.clipboard_managers,
            "{mode:o}"
        );
    }
}

#[test]
fn a_file_that_cannot_be_trusted_is_obeyed_in_the_strictest_way() {
    let folder = Folder::new();
    let (path, owner) = folder.file("screen-capture on\n", 0o664);
    assert_eq!(load(&path, owner), Policy::STRICT, "the group can write it");
    let (path, owner) = folder.file("screen-capture on\n", 0o666);
    assert_eq!(load(&path, owner), Policy::STRICT, "everybody can write it");
    let (path, owner) = folder.file("screen-capture on\n", 0o644);
    assert_eq!(
        load(&path, owner.wrapping_add(1)),
        Policy::STRICT,
        "another owner"
    );
    let (path, owner) = folder.file(&"# ".repeat(MOST_BYTES as usize), 0o644);
    assert_eq!(load(&path, owner), Policy::STRICT, "too big");
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert_eq!(load(&path, owner), Policy::STRICT, "not a plain file");
}

#[test]
fn a_file_that_is_there_and_cannot_be_opened_is_obeyed_in_the_strictest_way() {
    // Root opens anything: there is nothing to refuse it with.
    if rustix::process::geteuid().is_root() {
        return;
    }
    let folder = Folder::new();
    let (path, owner) = folder.file("screen-capture on\n", 0o000);
    assert_eq!(load(&path, owner), Policy::STRICT);
}

#[test]
fn a_file_with_a_mistake_is_obeyed_in_the_strictest_way_and_not_ignored() {
    let folder = Folder::new();
    let (path, owner) = folder.file("screen-capture on\nnonsense\n", 0o644);
    assert_eq!(load(&path, owner), Policy::STRICT);
}

#[test]
fn what_is_not_installed_is_everything_on() {
    assert_eq!(current(), Policy::default());
}
