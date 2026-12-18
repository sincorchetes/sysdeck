use std::{fs, path::Path, time::Duration};

use super::*;
use crate::{
    ops::{
        Operation, run,
        tests::{pinned, places},
    },
    scratch::Scratch,
};

fn trash(scratch: &Scratch, folder: &str, names: &[&str]) -> crate::ops::Report {
    let operation = Operation::Trash {
        folder: scratch.path(folder),
        targets: pinned(&scratch.path(folder), names),
    };
    run(&places(scratch), &operation).unwrap()
}

#[test]
fn the_date_is_written_as_the_specification_wants() {
    assert_eq!(date(0), "1970-01-01T00:00:00");
    assert_eq!(date(951_782_400), "2000-02-29T00:00:00");
    assert_eq!(date(1_796_223_845), "2026-12-02T15:04:05");
    assert_eq!(date(4_102_444_799), "2099-12-31T23:59:59");
}

#[test]
fn a_path_is_escaped_but_the_slashes_stay() {
    assert_eq!(
        encode(Path::new("/home/a b/ñ.txt")),
        "/home/a%20b/%C3%B1.txt"
    );
    assert_eq!(encode(Path::new("/x/50%")), "/x/50%25");
}

#[test]
fn the_record_says_where_it_came_from_and_when() {
    let at = UNIX_EPOCH + Duration::from_secs(1_796_223_845);
    assert_eq!(
        record(Path::new("/home/ana/a b"), at),
        "[Trash Info]\nPath=/home/ana/a%20b\nDeletionDate=2026-12-02T15:04:05\n"
    );
}

#[test]
fn a_file_goes_to_the_trash_with_its_record_and_leaves_its_place() {
    let scratch = Scratch::new();
    scratch.file("home/work/a b.txt", "keep me");
    let report = trash(&scratch, "home/work", &["a b.txt"]);
    assert_eq!(report.done, 1);
    assert!(!scratch.path("home/work/a b.txt").exists());
    let saved = scratch.path("home/.trash/files/a b.txt");
    assert_eq!(fs::read_to_string(saved).unwrap(), "keep me");
    let info = fs::read_to_string(scratch.path("home/.trash/info/a b.txt.trashinfo")).unwrap();
    assert!(info.starts_with("[Trash Info]\nPath="));
    assert!(info.contains("/home/work/a%20b.txt\nDeletionDate=20"));
}

#[test]
fn the_trash_is_private_to_the_user() {
    let scratch = Scratch::new();
    scratch.file("home/f", "x");
    trash(&scratch, "home", &["f"]);
    let mode = fs::metadata(scratch.path("home/.trash/files")).unwrap();
    assert_eq!(
        std::os::unix::fs::PermissionsExt::mode(&mode.permissions()) & 0o077,
        0
    );
}

#[test]
fn a_folder_goes_whole_and_a_name_that_is_in_the_trash_gets_a_number() {
    let scratch = Scratch::new();
    scratch.file("home/w/tree/inner", "1");
    trash(&scratch, "home/w", &["tree"]);
    scratch.file("home/w/tree/other", "2");
    trash(&scratch, "home/w", &["tree"]);
    assert!(scratch.path("home/.trash/files/tree/inner").exists());
    assert!(scratch.path("home/.trash/files/tree (2)/other").exists());
    assert!(scratch.path("home/.trash/info/tree (2).trashinfo").exists());
}

#[test]
fn a_link_goes_as_a_link_and_what_it_leads_to_stays() {
    let scratch = Scratch::new();
    scratch.file("home/w/real", "x");
    std::os::unix::fs::symlink(scratch.path("home/w/real"), scratch.path("home/w/l")).unwrap();
    trash(&scratch, "home/w", &["l"]);
    assert!(scratch.path("home/w/real").exists());
    let sent = fs::symlink_metadata(scratch.path("home/.trash/files/l")).unwrap();
    assert!(sent.is_symlink());
}

#[test]
fn what_is_already_in_the_trash_is_not_sent_again() {
    let scratch = Scratch::new();
    scratch.file("home/f", "x");
    trash(&scratch, "home", &["f"]);
    let again = trash(&scratch, "home/.trash/files", &["f"]);
    assert_eq!(again.failed, 1);
    assert!(again.told[0].contains("delete it for good"));
    assert!(scratch.path("home/.trash/files/f").exists());
}

#[test]
fn a_relative_path_or_a_missing_thing_is_refused_and_leaves_no_record() {
    let scratch = Scratch::new();
    let places = places(&scratch);
    assert!(send(&places, Path::new("relative/file")).is_err());
    assert!(send(&places, &scratch.path("home/ghost")).is_err());
    let info = scratch.path("home/.trash/info");
    assert!(!info.exists() || fs::read_dir(info).unwrap().count() == 0);
}
