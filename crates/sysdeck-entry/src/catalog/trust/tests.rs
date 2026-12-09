use std::os::unix::fs::symlink;

use super::*;
use crate::testing::Scratch;

fn why(result: Result<impl std::fmt::Debug, Distrust>) -> (Why, PathBuf) {
    let distrust = result.expect_err("expected the place to be distrusted");
    (distrust.why, distrust.path)
}

#[test]
fn a_folder_of_the_trusted_user_that_others_cannot_write_is_trusted() {
    let scratch = Scratch::new("good");
    let dir = scratch.dir("sessions", 0o755);

    let real = scratch.trust().check_dir(&dir).unwrap();

    assert_eq!(real, fs::canonicalize(&dir).unwrap());
}

#[test]
fn a_folder_that_group_or_others_can_write_is_not() {
    let scratch = Scratch::new("writable");
    for mode in [0o775, 0o757, 0o777, 0o770] {
        let dir = scratch.dir("sessions", mode);
        let (reason, path) = why(scratch.trust().check_dir(&dir));
        assert_eq!(reason, Why::WritableByOthers, "{mode:o}");
        assert_eq!(path, fs::canonicalize(&dir).unwrap());
    }
}

#[test]
fn the_last_folder_has_no_sticky_exception() {
    let scratch = Scratch::new("sticky-last");
    let dir = scratch.dir("sessions", 0o1777);

    assert_eq!(
        why(scratch.trust().check_dir(&dir)).0,
        Why::WritableByOthers
    );
}

#[test]
fn a_folder_above_may_be_writable_when_it_is_sticky_and_not_when_it_is_not() {
    let scratch = Scratch::new("sticky-above");
    scratch.dir("shared", 0o1777);
    let below = scratch.dir("shared/sessions", 0o755);
    assert!(scratch.trust().check_dir(&below).is_ok());

    // The same without the sticky bit: anyone could rename `sessions` away and put theirs.
    let shared = scratch.dir("shared", 0o777);
    let (reason, path) = why(scratch.trust().check_dir(&below));
    assert_eq!(reason, Why::WritableByOthers);
    assert_eq!(path, fs::canonicalize(shared).unwrap());
}

#[test]
fn a_folder_of_another_user_is_not_trusted() {
    let scratch = Scratch::new("owner");
    let dir = scratch.dir("sessions", 0o755);
    let someone_else = Trust::new(scratch.uid() + 1, scratch.root());

    assert_eq!(why(someone_else.check_dir(&dir)).0, Why::WrongOwner);
}

#[test]
fn a_folder_outside_the_anchor_is_not_trusted() {
    let scratch = Scratch::new("inside");
    let other = Scratch::new("outside");
    let dir = scratch.dir("sessions", 0o755);

    let elsewhere = Trust::new(scratch.uid(), other.root());

    assert_eq!(why(elsewhere.check_dir(&dir)).0, Why::OutsideAnchor);
}

#[test]
fn a_link_is_followed_and_what_it_leads_to_is_what_is_checked() {
    let scratch = Scratch::new("link");
    scratch.dir("real", 0o777);
    let link = scratch.root().join("link");
    symlink(scratch.root().join("real"), &link).unwrap();

    let (reason, path) = why(scratch.trust().check_dir(&link));
    assert_eq!(reason, Why::WritableByOthers);
    assert_eq!(path, fs::canonicalize(scratch.root().join("real")).unwrap());

    scratch.dir("real", 0o755);
    assert!(scratch.trust().check_dir(&link).is_ok());
}

#[test]
fn a_missing_folder_and_a_file_are_told_apart() {
    let scratch = Scratch::new("missing");
    scratch.file("not-a-folder", "x", 0o644);

    assert_eq!(
        why(scratch.trust().check_dir(&scratch.root().join("nothing"))).0,
        Why::Unreadable
    );
    assert_eq!(
        why(scratch
            .trust()
            .check_dir(&scratch.root().join("not-a-folder")))
        .0,
        Why::NotADirectory
    );
}

#[test]
fn a_file_of_the_trusted_user_that_others_cannot_write_is_opened() {
    let scratch = Scratch::new("file");
    let file = scratch.file("a.desktop", "x", 0o644);

    assert!(scratch.trust().open_file(&file).is_ok());
    // A read-only file, like the ones in the store of NixOS.
    let readonly = scratch.file("b.desktop", "x", 0o444);
    assert!(scratch.trust().open_file(&readonly).is_ok());
}

#[test]
fn a_file_that_group_or_others_can_write_is_not_opened() {
    let scratch = Scratch::new("file-writable");
    for mode in [0o664, 0o646, 0o666] {
        let file = scratch.file("a.desktop", "x", mode);
        assert_eq!(
            why(scratch.trust().open_file(&file)).0,
            Why::WritableByOthers,
            "{mode:o}"
        );
    }
}

#[test]
fn a_file_of_another_user_a_folder_and_a_missing_file_are_not_opened() {
    let scratch = Scratch::new("file-other");
    let file = scratch.file("a.desktop", "x", 0o644);
    let someone_else = Trust::new(scratch.uid() + 1, scratch.root());
    assert_eq!(why(someone_else.open_file(&file)).0, Why::WrongOwner);

    let dir = scratch.dir("a-folder.desktop", 0o755);
    assert_eq!(why(scratch.trust().open_file(&dir)).0, Why::NotAFile);
    assert_eq!(
        why(scratch
            .trust()
            .open_file(&scratch.root().join("none.desktop")))
        .0,
        Why::Unreadable
    );
}

#[test]
fn a_link_to_a_file_is_followed_and_the_file_is_what_is_checked() {
    let scratch = Scratch::new("file-link");
    let target = scratch.file("target", "x", 0o666);
    let link = scratch.root().join("a.desktop");
    symlink(&target, &link).unwrap();

    assert_eq!(
        why(scratch.trust().open_file(&link)).0,
        Why::WritableByOthers
    );

    scratch.file("target", "x", 0o644);
    assert!(scratch.trust().open_file(&link).is_ok());
}
