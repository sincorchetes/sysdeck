//! What stops a restore **before** a byte is written, and what makes one stop midway and take back
//! all it did.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;

use common::{at, tree, world};
use sysdeck_backup_repo::{NodeId, Record};
use sysdeck_backup_restore::{Dir, Limits, Observer, RestoreError, Step, restore};

fn nothing_written(w: &common::World) {
    assert!(tree(&w.out()).is_empty(), "{:?}", tree(&w.out()));
}

#[test]
fn a_file_or_a_folder_is_written_under_its_own_name_and_the_report_counts_it() {
    let w = world(&[
        ("top/a.txt", Record::file(b"hello")),
        ("top/sub/b.txt", Record::file(b"bee").mode(0o600)),
        ("top/sub/empty", Record::file(b"")),
    ]);
    let report = w.restore("top").unwrap();
    assert_eq!((report.files, report.folders, report.bytes), (3, 2, 8));
    assert_eq!(fs::read(w.out().join("top/a.txt")).unwrap(), b"hello");
    assert_eq!(fs::read(w.out().join("top/sub/empty")).unwrap(), b"");
    let other = world(&[("top/a.txt", Record::file(b"hello"))]);
    let one = other.restore("top/a.txt").unwrap();
    assert_eq!((one.files, one.folders), (1, 0));
    assert_eq!(fs::read(other.out().join("a.txt")).unwrap(), b"hello");
    let whole = other.restore_with(&other.request("")).unwrap_err();
    assert_eq!(
        whole,
        RestoreError::NotEmpty,
        "the folder already has the file"
    );
}

#[test]
fn what_was_confirmed_is_what_is_written_or_nothing_is() {
    let w = world(&[("top/a", Record::file(b"x"))]);
    let mut request = w.request("top");
    request.expect = NodeId::new(&"0".repeat(64)).unwrap();
    assert_eq!(w.restore_with(&request), Err(RestoreError::Changed));
    nothing_written(&w);
    let mut missing = w.request("top");
    missing.path = at("nothing");
    assert_eq!(w.restore_with(&missing), Err(RestoreError::NotFound));
    nothing_written(&w);
}

#[test]
fn a_folder_that_is_not_empty_is_never_written_into() {
    let w = world(&[("top/a", Record::file(b"x"))]);
    fs::write(w.out().join("mine"), b"already").unwrap();
    assert_eq!(w.restore("top"), Err(RestoreError::NotEmpty));
    assert_eq!(
        fs::read(w.out().join("mine")).unwrap(),
        b"already",
        "and what was there is still there"
    );
}

#[test]
fn more_entries_than_the_limit_stop_it_before_anything_is_written() {
    let w = world(&[
        ("top/a", Record::file(b"1")),
        ("top/b", Record::file(b"2")),
        ("top/c", Record::file(b"3")),
    ]);
    let mut request = w.request("top");
    request.limits = Limits {
        entries: 3,
        ..Limits::default()
    };
    assert_eq!(
        w.restore_with(&request),
        Err(RestoreError::TooMany),
        "the folder and three files are four"
    );
    nothing_written(&w);
    request.limits.entries = 4;
    assert!(
        w.restore_with(&request).is_ok(),
        "exactly the limit is allowed"
    );
}

#[test]
fn a_tree_deeper_than_the_limit_stops_it_and_one_at_the_limit_does_not() {
    let w = world(&[("top/a/b/c/leaf", Record::file(b"x"))]);
    let mut request = w.request("top");
    request.limits = Limits {
        depth: 3,
        ..Limits::default()
    };
    assert_eq!(w.restore_with(&request), Err(RestoreError::TooDeep));
    nothing_written(&w);
    request.limits.depth = 4;
    assert!(w.restore_with(&request).is_ok());
}

#[test]
fn the_targets_of_the_links_together_are_bounded_too() {
    let w = world(&[
        ("top/a", Record::symlink("0123456789")),
        ("top/b", Record::symlink("0123456789")),
    ]);
    let mut request = w.request("top");
    request.limits = Limits {
        link_bytes: 19,
        ..Limits::default()
    };
    assert_eq!(w.restore_with(&request), Err(RestoreError::TooMany));
    request.limits.link_bytes = 20;
    assert!(w.restore_with(&request).is_ok());
}

#[test]
fn a_name_that_is_not_plain_or_too_long_is_left_out_and_counted() {
    let long = "x".repeat(256);
    let fits = "y".repeat(255);
    let w = world(&[
        ("top/ok", Record::file(b"1")),
        ("top/back\\slash", Record::file(b"2")),
        (&format!("top/{long}"), Record::file(b"3")),
        (&format!("top/{fits}"), Record::file(b"4")),
        ("top/up/../x", Record::file(b"5")),
        ("top/line\nbreak", Record::file(b"6")),
    ]);
    let report = w.restore("top").unwrap();
    let seen: Vec<String> = tree(&w.out()).into_iter().map(|(p, _)| p).collect();
    assert_eq!(
        seen,
        [
            "top".to_owned(),
            "top/ok".to_owned(),
            "top/up".to_owned(),
            format!("top/{fits}")
        ]
    );
    assert_eq!(
        report.names_refused, 4,
        "the backslash, the long one, `..` and the line break"
    );
    assert_eq!(fs::read_dir(w.outside()).unwrap().count(), 0);
}

/// Puts something where the file that is made third is to have its name, as an enemy that wins a
/// race would.
struct Squatter {
    name: std::path::PathBuf,
    made: u32,
}

impl Observer for Squatter {
    fn at(&mut self, step: Step) {
        if step == Step::StagingCreated {
            self.made += 1;
            if self.made == 3 {
                let _ = fs::write(&self.name, b"mine");
            }
        }
    }
}

#[test]
fn a_name_that_is_taken_when_the_file_is_to_have_it_is_never_replaced_and_all_is_taken_back() {
    let w = world(&[
        ("top/a", Record::file(b"first")),
        ("top/b", Record::file(b"second")),
        ("top/c", Record::file(b"third")),
        ("top/d", Record::file(b"fourth")),
    ]);
    let request = w.request("top");
    let target = Dir::open(&w.out()).unwrap();
    let mut enemy = Squatter {
        name: w.out().join("top/c"),
        made: 0,
    };
    let result = restore(&w.repo, &request, &target, &mut enemy);
    assert_eq!(result, Err(RestoreError::Duplicate));
    assert_eq!(enemy.made, 3, "it stopped at the third");
    nothing_written(&w);
}

#[test]
fn a_file_that_says_it_is_larger_than_the_room_stops_it_before_anything_is_written() {
    let w = world(&[
        ("top/small", Record::file(b"x")),
        ("top/liar", Record::file(b"x").claiming(u64::MAX / 2)),
    ]);
    assert_eq!(w.restore("top"), Err(RestoreError::NoSpace));
    nothing_written(&w);
    let sum = world(&[
        ("top/a", Record::file(b"x").claiming(u64::MAX - 5)),
        ("top/b", Record::file(b"x").claiming(u64::MAX - 5)),
    ]);
    assert_eq!(
        sum.restore("top"),
        Err(RestoreError::NoSpace),
        "two that together overflow are not room either"
    );
    nothing_written(&sum);
}

#[test]
fn a_file_whose_content_is_not_what_it_says_is_not_left_under_its_name() {
    // It says 3 bytes and has 1, and is within the room: the copy finds out, and all is taken back.
    let w = world(&[
        ("top/a", Record::file(b"1")),
        ("top/b", Record::file(b"x").claiming(3)),
    ]);
    assert!(matches!(w.restore("top"), Err(RestoreError::Source(_))));
    nothing_written(&w);
}
