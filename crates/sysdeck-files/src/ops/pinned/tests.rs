//! What is confirmed is what is changed: the name of a listing that is another file by the time
//! of the yes is left alone.

use std::{fs, os::unix::fs::symlink};

use rustix::fs::{AtFlags, CWD, Timestamps, utimensat};

use super::*;
use crate::{
    ops::{
        Operation, run,
        tests::{pinned, places},
    },
    scratch::Scratch,
};

/// Makes the modification time of `path` a fixed past instant, so that a write after it is
/// told apart whatever the granularity of the clock.
fn long_ago(path: &std::path::Path) {
    let then = rustix::fs::Timespec {
        tv_sec: 1_000_000,
        tv_nsec: 0,
    };
    let times = Timestamps {
        last_access: then,
        last_modification: then,
    };
    utimensat(CWD, path, &times, AtFlags::SYMLINK_NOFOLLOW).unwrap();
}

fn remove(scratch: &Scratch, targets: Vec<Pinned>) -> crate::ops::Report {
    let operation = Operation::Remove {
        folder: scratch.root().into(),
        targets,
    };
    run(&places(scratch), &operation).unwrap()
}

#[test]
fn what_is_as_it_was_listed_is_deleted_a_tree_and_a_link_included() {
    let scratch = Scratch::new();
    scratch.file("tree/a/b/c", "1");
    scratch.file("tree/d", "2");
    scratch.file("outside/keep", "3");
    symlink(scratch.path("outside"), scratch.path("tree/link")).unwrap();
    scratch.file("plain", "4");
    let targets = pinned(scratch.root(), &["tree", "plain"]);
    let report = remove(&scratch, targets);
    assert_eq!((report.done, report.failed), (2, 0));
    assert!(!scratch.path("tree").exists() && !scratch.path("plain").exists());
    assert!(
        scratch.path("outside/keep").exists(),
        "a link is not followed"
    );
}

#[test]
fn a_name_that_is_another_file_by_the_time_of_the_yes_is_not_deleted() {
    let scratch = Scratch::new();
    scratch.file("report", "the one that was listed");
    long_ago(&scratch.path("report"));
    let targets = pinned(scratch.root(), &["report"]);
    // A download finishes under the same name: a new file, another inode.
    scratch.file("download", "the new one");
    fs::rename(scratch.path("download"), scratch.path("report")).unwrap();
    let report = remove(&scratch, targets);
    assert_eq!((report.done, report.failed), (0, 1));
    assert!(
        report.told[0].starts_with("report: it changed"),
        "{report:?}"
    );
    assert_eq!(
        fs::read_to_string(scratch.path("report")).unwrap(),
        "the new one"
    );
}

#[test]
fn a_file_written_in_place_after_it_was_listed_is_not_deleted() {
    let scratch = Scratch::new();
    scratch.file("log", "before");
    long_ago(&scratch.path("log"));
    let targets = pinned(scratch.root(), &["log"]);
    fs::write(scratch.path("log"), "after").unwrap();
    assert_eq!(remove(&scratch, targets).failed, 1);
    assert!(scratch.path("log").exists());
}

#[test]
fn a_name_that_became_a_link_or_a_folder_is_not_followed_or_emptied() {
    let scratch = Scratch::new();
    scratch.file("a", "file");
    scratch.file("b", "file");
    scratch.file("precious/data", "keep");
    let targets = pinned(scratch.root(), &["a", "b"]);
    fs::remove_file(scratch.path("a")).unwrap();
    symlink(scratch.path("precious"), scratch.path("a")).unwrap();
    fs::remove_file(scratch.path("b")).unwrap();
    scratch.file("b/inside", "folder now");
    let report = remove(&scratch, targets);
    assert_eq!((report.done, report.failed), (0, 2));
    assert!(scratch.path("precious/data").exists() && scratch.path("b/inside").exists());
}

#[test]
fn a_folder_that_was_swapped_for_another_is_not_emptied() {
    let scratch = Scratch::new();
    scratch.file("work/old", "listed");
    long_ago(&scratch.path("work"));
    let targets = pinned(scratch.root(), &["work"]);
    fs::remove_dir_all(scratch.path("work")).unwrap();
    scratch.file("work/new", "another folder, same name");
    assert_eq!(remove(&scratch, targets).failed, 1);
    assert!(scratch.path("work/new").exists());
}

#[test]
fn a_folder_that_gained_a_file_since_it_was_listed_is_refused_too() {
    let scratch = Scratch::new();
    scratch.file("work/old", "listed");
    long_ago(&scratch.path("work"));
    let targets = pinned(scratch.root(), &["work"]);
    scratch.file("work/arrived", "after the listing");
    assert_eq!(remove(&scratch, targets).failed, 1);
    assert!(scratch.path("work/arrived").exists());
}

#[test]
fn an_entry_that_was_never_pinned_is_not_touched() {
    let scratch = Scratch::new();
    scratch.file("a", "x");
    let targets = vec![Pinned {
        name: "a".into(),
        pin: None,
    }];
    assert_eq!(remove(&scratch, targets).failed, 1);
    assert!(scratch.path("a").exists());
}

#[test]
fn a_folder_that_became_a_link_is_not_entered_at_all() {
    let scratch = Scratch::new();
    scratch.file("docs/report", "x");
    scratch.file("elsewhere/report", "must stay");
    let targets = pinned(&scratch.path("docs"), &["report"]);
    fs::remove_dir_all(scratch.path("docs")).unwrap();
    symlink(scratch.path("elsewhere"), scratch.path("docs")).unwrap();
    let operation = Operation::Remove {
        folder: scratch.path("docs"),
        targets,
    };
    let report = run(&places(&scratch), &operation).unwrap();
    assert_eq!((report.done, report.failed), (0, 1));
    assert!(scratch.path("elsewhere/report").exists());
}

#[test]
fn sending_to_the_trash_checks_the_pin_too() {
    let scratch = Scratch::new();
    scratch.file("home/a", "listed");
    long_ago(&scratch.path("home/a"));
    let targets = pinned(&scratch.path("home"), &["a"]);
    scratch.file("home/swap", "new");
    fs::rename(scratch.path("home/swap"), scratch.path("home/a")).unwrap();
    let operation = Operation::Trash {
        folder: scratch.path("home"),
        targets,
    };
    let report = run(&places(&scratch), &operation).unwrap();
    assert_eq!((report.done, report.failed), (0, 1));
    assert_eq!(fs::read_to_string(scratch.path("home/a")).unwrap(), "new");
}

#[test]
fn what_the_listing_does_not_say_is_looked_at_and_what_it_says_is_believed() {
    let never = || -> Result<FileType, Errno> { panic!("looked at what was said") };
    assert_eq!(folder_by(FileType::Directory, never), Ok(true));
    assert_eq!(folder_by(FileType::RegularFile, never), Ok(false));
    assert_eq!(folder_by(FileType::Symlink, never), Ok(false));
    assert_eq!(
        folder_by(FileType::Unknown, || Ok(FileType::Directory)),
        Ok(true)
    );
    assert_eq!(
        folder_by(FileType::Unknown, || Ok(FileType::RegularFile)),
        Ok(false)
    );
    assert_eq!(
        folder_by(FileType::Unknown, || Err(Errno::NOENT)),
        Err(Errno::NOENT)
    );
}

#[test]
fn a_tree_deeper_than_the_bound_is_refused_where_it_gets_too_deep() {
    let scratch = Scratch::new();
    // Made one level at a time through descriptors, since no path could be that long.
    let root = open(scratch.root(), directory_flags(), Mode::empty()).unwrap();
    rustix::fs::mkdirat(&root, "tree", Mode::from_raw_mode(0o700)).unwrap();
    let mut below = openat(&root, "tree", directory_flags(), Mode::empty()).unwrap();
    for _ in 0..=MAX_DEPTH {
        rustix::fs::mkdirat(&below, "d", Mode::from_raw_mode(0o700)).unwrap();
        below = openat(&below, "d", directory_flags(), Mode::empty()).unwrap();
    }
    let pin = pinned(scratch.root(), &["tree"])[0].pin;
    let refused = Anchor::open(scratch.root()).unwrap().remove("tree", pin);
    assert_eq!(refused.unwrap_err().kind(), io::ErrorKind::InvalidInput);
    assert!(
        scratch.path("tree").exists(),
        "what is too deep is left as it is"
    );
    // One level less than the bound is taken away whole.
    let ok = Scratch::new();
    let root = open(ok.root(), directory_flags(), Mode::empty()).unwrap();
    rustix::fs::mkdirat(&root, "tree", Mode::from_raw_mode(0o700)).unwrap();
    let mut below = openat(&root, "tree", directory_flags(), Mode::empty()).unwrap();
    for _ in 0..MAX_DEPTH - 2 {
        rustix::fs::mkdirat(&below, "d", Mode::from_raw_mode(0o700)).unwrap();
        below = openat(&below, "d", directory_flags(), Mode::empty()).unwrap();
    }
    let pin = pinned(ok.root(), &["tree"])[0].pin;
    Anchor::open(ok.root())
        .unwrap()
        .remove("tree", pin)
        .unwrap();
    assert!(!ok.path("tree").exists());
}

#[test]
fn a_tree_that_is_too_deep_is_refused_and_not_followed_forever() {
    let scratch = Scratch::new();
    let mut deep = String::new();
    for _ in 0..40 {
        deep.push_str("d/");
    }
    scratch.file(&format!("tree/{deep}f"), "x");
    let anchor = Anchor::open(scratch.root()).unwrap();
    let pin = pinned(scratch.root(), &["tree"])[0].pin;
    assert!(anchor.remove("tree", pin).is_ok());
    // The bound itself: one level more than it allows is refused.
    let fd = open(scratch.root(), directory_flags(), Mode::empty()).unwrap();
    assert!(empty(&fd, MAX_DEPTH).is_err());
}
