use std::fs;

use super::*;
use crate::{
    ops::{
        Operation, run,
        tests::{pinned, places},
    },
    scratch::Scratch,
};

fn trashed(scratch: &Scratch, path: &str) -> Places {
    let places = places(scratch);
    let (folder, name) = path.rsplit_once('/').unwrap();
    let operation = Operation::Trash {
        folder: scratch.path(folder),
        targets: pinned(&scratch.path(folder), &[name]),
    };
    assert_eq!(run(&places, &operation).unwrap().done, 1);
    places
}

fn restore_all(places: &Places, names: &[&str]) -> Report {
    let operation = Operation::Restore {
        names: names.iter().map(|n| (*n).to_owned()).collect(),
    };
    run(places, &operation).unwrap()
}

#[test]
fn a_thing_goes_back_where_it_was_and_its_record_goes_with_it() {
    let scratch = Scratch::new();
    scratch.file("home/work/a.txt", "back");
    let places = trashed(&scratch, "home/work/a.txt");
    assert!(!scratch.path("home/work/a.txt").exists());
    assert_eq!(restore_all(&places, &["a.txt"]).done, 1);
    assert_eq!(
        fs::read_to_string(scratch.path("home/work/a.txt")).unwrap(),
        "back"
    );
    assert!(!scratch.path("home/.trash/files/a.txt").exists());
    assert!(!scratch.path("home/.trash/info/a.txt.trashinfo").exists());
}

#[test]
fn a_folder_with_what_is_in_it_goes_back_whole() {
    let scratch = Scratch::new();
    scratch.file("home/work/tree/inner/f", "x");
    let places = trashed(&scratch, "home/work/tree");
    restore_all(&places, &["tree"]);
    assert!(scratch.path("home/work/tree/inner/f").exists());
}

#[test]
fn if_the_place_is_taken_it_gets_a_number_and_nothing_is_replaced() {
    let scratch = Scratch::new();
    scratch.file("home/work/a.txt", "old one");
    let places = trashed(&scratch, "home/work/a.txt");
    scratch.file("home/work/a.txt", "new one");
    assert_eq!(restore_all(&places, &["a.txt"]).done, 1);
    assert_eq!(
        fs::read_to_string(scratch.path("home/work/a.txt")).unwrap(),
        "new one"
    );
    assert_eq!(
        fs::read_to_string(scratch.path("home/work/a (2).txt")).unwrap(),
        "old one"
    );
}

#[test]
fn if_the_folder_it_came_from_is_gone_it_stays_in_the_trash_and_says_so() {
    let scratch = Scratch::new();
    scratch.file("home/work/a.txt", "x");
    let places = trashed(&scratch, "home/work/a.txt");
    fs::remove_dir(scratch.path("home/work")).unwrap();
    let report = restore_all(&places, &["a.txt"]);
    assert_eq!((report.done, report.failed), (0, 1));
    assert!(report.told[0].contains("is gone"), "{:?}", report.told);
    assert!(scratch.path("home/.trash/files/a.txt").exists());
}

#[test]
fn a_record_that_is_no_good_is_refused() {
    let scratch = Scratch::new();
    let places = places(&scratch);
    fs::create_dir_all(places.files()).unwrap();
    fs::create_dir_all(places.info()).unwrap();
    for (name, record) in [
        ("rel", "[Trash Info]\nPath=relative/x\n"),
        ("nul", "[Trash Info]\nPath=/tmp/a%00b\n"),
        ("esc", "[Trash Info]\nPath=/tmp/a%zz\n"),
        ("none", "[Trash Info]\nDeletionDate=2026-01-01T00:00:00\n"),
        ("root", "[Trash Info]\nPath=/\n"),
    ] {
        fs::write(places.files().join(name), "x").unwrap();
        fs::write(places.info().join(format!("{name}.trashinfo")), record).unwrap();
        let report = restore_all(&places, &[name]);
        assert_eq!((report.done, report.failed), (0, 1), "{name}");
        assert!(places.files().join(name).exists(), "{name}");
    }
}

#[test]
fn a_thing_with_no_record_cannot_be_put_back() {
    let scratch = Scratch::new();
    let places = places(&scratch);
    fs::create_dir_all(places.files()).unwrap();
    fs::write(places.files().join("orphan"), "x").unwrap();
    assert_eq!(restore_all(&places, &["orphan"]).failed, 1);
}

#[test]
fn deleting_for_good_from_the_trash_takes_the_record_too() {
    let scratch = Scratch::new();
    scratch.file("home/work/a.txt", "x");
    let places = trashed(&scratch, "home/work/a.txt");
    let operation = Operation::Remove {
        folder: places.files(),
        targets: pinned(&places.files(), &["a.txt"]),
    };
    assert_eq!(run(&places, &operation).unwrap().done, 1);
    assert!(!scratch.path("home/.trash/files/a.txt").exists());
    assert!(!scratch.path("home/.trash/info/a.txt.trashinfo").exists());
}

#[test]
fn emptying_removes_everything_and_the_records_and_an_unused_trash_is_nothing() {
    let scratch = Scratch::new();
    scratch.file("home/work/a", "1");
    scratch.file("home/work/tree/b", "2");
    let places = trashed(&scratch, "home/work/a");
    trashed(&scratch, "home/work/tree");
    assert_eq!(run(&places, &Operation::Empty).unwrap().done, 2);
    assert_eq!(fs::read_dir(places.files()).unwrap().count(), 0);
    assert_eq!(fs::read_dir(places.info()).unwrap().count(), 0);
    let unused = Scratch::new();
    assert_eq!(
        run(&super::super::tests::places(&unused), &Operation::Empty)
            .unwrap()
            .done,
        0
    );
}

#[test]
fn what_the_trash_remembers_is_shown_cleaned_and_bounded() {
    let scratch = Scratch::new();
    scratch.file("home/work/a b.txt", "x");
    let places = trashed(&scratch, "home/work/a b.txt");
    let first = origin(&places, "a b.txt").unwrap();
    assert!(first.path.ends_with("/home/work/a b.txt"));
    assert_eq!(first.deleted.len(), 19);
    assert!(origin(&places, "nothing").is_none());
    fs::write(
        places.info().join("odd.trashinfo"),
        "[Trash Info]\nPath=/tmp/a%1Bb\nDeletionDate=x\u{7}y\n",
    )
    .unwrap();
    let odd = origin(&places, "odd").unwrap();
    assert_eq!(odd.path, "/tmp/a?b");
    assert_eq!(odd.deleted, "x?y");
}

#[test]
fn a_record_is_read_only_up_to_a_limit() {
    let scratch = Scratch::new();
    let places = places(&scratch);
    fs::create_dir_all(places.info()).unwrap();
    let long = format!("[Trash Info]\nPath=/tmp/x\n{}", "#".repeat(100_000));
    fs::write(places.info().join("big.trashinfo"), long).unwrap();
    assert_eq!(origin(&places, "big").unwrap().path, "/tmp/x");
}

#[test]
fn the_escapes_are_undone_and_a_bad_one_is_an_error() {
    assert_eq!(decode("/a%20b%C3%B1").unwrap(), "/a bñ".as_bytes());
    assert!(decode("%2").is_err());
    assert!(decode("%00").is_err());
}
