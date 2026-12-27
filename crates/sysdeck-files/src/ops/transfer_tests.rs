//! Copying and moving.

use std::{
    fs,
    os::unix::{fs::PermissionsExt, net::UnixListener},
    path::Path,
};

use super::{tests::places, *};
use crate::scratch::Scratch;

fn paste(scratch: &Scratch, from: &str, to: &str, names: &[&str], cut: bool) -> Report {
    let operation = Operation::Paste {
        from: scratch.path(from),
        to: scratch.path(to),
        names: names.iter().map(|n| (*n).to_owned()).collect(),
        cut,
    };
    run(&places(scratch), &operation).unwrap()
}

fn text(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

#[test]
fn a_copy_leaves_the_original_and_keeps_the_permissions() {
    let scratch = Scratch::new();
    let source = scratch.file("a/tool.sh", "echo");
    fs::set_permissions(&source, fs::Permissions::from_mode(0o750)).unwrap();
    fs::create_dir(scratch.path("b")).unwrap();
    assert_eq!(paste(&scratch, "a", "b", &["tool.sh"], false).done, 1);
    assert_eq!(text(&scratch.path("b/tool.sh")), "echo");
    assert_eq!(text(&source), "echo");
    let mode = fs::metadata(scratch.path("b/tool.sh"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o7777, 0o750);
}

#[test]
fn a_folder_is_copied_with_everything_in_it_and_its_links_stay_links() {
    let scratch = Scratch::new();
    scratch.file("a/tree/one", "1");
    scratch.file("a/tree/sub/two", "2");
    std::os::unix::fs::symlink("one", scratch.path("a/tree/link")).unwrap();
    fs::create_dir(scratch.path("b")).unwrap();
    assert_eq!(paste(&scratch, "a", "b", &["tree"], false).done, 1);
    assert_eq!(text(&scratch.path("b/tree/sub/two")), "2");
    let link = scratch.path("b/tree/link");
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(fs::read_link(&link).unwrap(), Path::new("one"));
}

#[test]
fn a_name_that_is_taken_gets_a_number_and_nothing_is_overwritten() {
    let scratch = Scratch::new();
    scratch.file("a/f.txt", "new");
    scratch.file("b/f.txt", "old");
    paste(&scratch, "a", "b", &["f.txt"], false);
    paste(&scratch, "a", "b", &["f.txt"], false);
    assert_eq!(text(&scratch.path("b/f.txt")), "old");
    assert_eq!(text(&scratch.path("b/f (2).txt")), "new");
    assert_eq!(text(&scratch.path("b/f (3).txt")), "new");
}

#[test]
fn pasting_a_copy_into_its_own_folder_makes_a_numbered_copy() {
    let scratch = Scratch::new();
    scratch.file("a/f", "x");
    assert_eq!(paste(&scratch, "a", "a", &["f"], false).done, 1);
    assert_eq!(text(&scratch.path("a/f (2)")), "x");
}

#[test]
fn a_move_takes_the_original_away_and_into_the_same_folder_it_does_nothing() {
    let scratch = Scratch::new();
    scratch.file("a/f", "x");
    fs::create_dir(scratch.path("b")).unwrap();
    assert_eq!(paste(&scratch, "a", "a", &["f"], true).done, 1);
    assert!(scratch.path("a/f").exists() && !scratch.path("a/f (2)").exists());
    assert_eq!(paste(&scratch, "a", "b", &["f"], true).done, 1);
    assert!(!scratch.path("a/f").exists());
    assert_eq!(text(&scratch.path("b/f")), "x");
}

#[test]
fn a_move_does_not_replace_what_is_there() {
    let scratch = Scratch::new();
    scratch.file("a/f", "new");
    scratch.file("b/f", "old");
    paste(&scratch, "a", "b", &["f"], true);
    assert_eq!(text(&scratch.path("b/f")), "old");
    assert_eq!(text(&scratch.path("b/f (2)")), "new");
}

#[test]
fn a_folder_does_not_go_into_itself_by_a_path_or_through_a_link() {
    let scratch = Scratch::new();
    scratch.file("a/tree/f", "x");
    for cut in [false, true] {
        let report = paste(&scratch, "a", "a/tree", &["tree"], cut);
        assert_eq!((report.done, report.failed), (0, 1));
    }
    std::os::unix::fs::symlink(scratch.path("a/tree"), scratch.path("a/door")).unwrap();
    let report = paste(&scratch, "a", "a/door", &["tree"], false);
    assert_eq!(report.failed, 1);
    assert!(!scratch.path("a/tree/tree").exists());
}

#[test]
fn what_is_not_a_file_a_folder_or_a_link_is_not_copied() {
    let scratch = Scratch::new();
    scratch.file("a/tree/f", "x");
    let _socket = UnixListener::bind(scratch.path("a/tree/sock")).unwrap();
    fs::create_dir(scratch.path("b")).unwrap();
    assert_eq!(paste(&scratch, "a", "b", &["tree"], false).done, 1);
    assert!(scratch.path("b/tree/f").exists());
    assert!(!scratch.path("b/tree/sock").exists());
    let alone = paste(&scratch, "a/tree", "b", &["sock"], false);
    assert_eq!(alone.failed, 1, "asked for by itself, it is refused");
}

#[test]
fn a_tree_that_is_nested_too_deep_is_refused_and_leaves_nothing_behind() {
    let scratch = Scratch::new();
    let mut deep = String::from("a/tree");
    for _ in 0..70 {
        deep.push_str("/d");
    }
    fs::create_dir_all(scratch.path(&deep)).unwrap();
    fs::create_dir(scratch.path("b")).unwrap();
    let report = paste(&scratch, "a", "b", &["tree"], false);
    assert_eq!(report.failed, 1);
    assert!(report.told[0].contains("too deep"));
    assert!(!scratch.path("b/tree").exists());
}

#[test]
fn a_missing_source_is_a_failure_of_that_name_only() {
    let scratch = Scratch::new();
    scratch.file("a/real", "x");
    fs::create_dir(scratch.path("b")).unwrap();
    let report = paste(&scratch, "a", "b", &["ghost", "real"], false);
    assert_eq!((report.done, report.failed), (1, 1));
}

fn mode_of(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o7777
}

#[test]
fn a_copy_does_not_keep_the_bits_that_run_a_file_as_its_owner_or_group() {
    let scratch = Scratch::new();
    let source = scratch.file("a/tool", "echo");
    fs::set_permissions(&source, fs::Permissions::from_mode(0o6755)).unwrap();
    fs::create_dir(scratch.path("b")).unwrap();
    assert_eq!(paste(&scratch, "a", "b", &["tool"], false).done, 1);
    assert_eq!(mode_of(&scratch.path("b/tool")), 0o755);
    assert_eq!(mode_of(&source), 0o6755, "the original is not touched");
}

#[test]
fn a_copied_folder_keeps_its_sticky_bit_and_not_the_one_of_its_group() {
    let scratch = Scratch::new();
    scratch.file("a/shared/one", "1");
    fs::set_permissions(scratch.path("a/shared"), fs::Permissions::from_mode(0o3770)).unwrap();
    fs::create_dir(scratch.path("b")).unwrap();
    assert_eq!(paste(&scratch, "a", "b", &["shared"], false).done, 1);
    assert_eq!(mode_of(&scratch.path("b/shared")), 0o1770);
}
