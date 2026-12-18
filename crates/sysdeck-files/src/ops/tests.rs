use std::{fs, io};

use super::*;
use crate::scratch::Scratch;

pub(super) fn places(scratch: &Scratch) -> Places {
    Places::new(scratch.path("home"), scratch.path("home/.trash"))
}

/// What these names are in `folder` now, as a listing made just before would have pinned them.
pub(crate) fn pinned(folder: &std::path::Path, list: &[&str]) -> Vec<Pinned> {
    list.iter()
        .map(|name| Pinned {
            name: (*name).to_owned(),
            pin: fs::symlink_metadata(folder.join(name))
                .ok()
                .map(|m| Pin::of(&m)),
        })
        .collect()
}

#[test]
fn a_file_and_a_folder_are_made_and_never_over_what_exists() {
    let scratch = Scratch::new();
    let here = scratch.root().to_path_buf();
    let make = |name: &str, is_folder| Operation::Create {
        folder: here.clone(),
        name: name.into(),
        is_folder,
    };
    let places = places(&scratch);
    assert_eq!(run(&places, &make("a.txt", false)).unwrap().done, 1);
    assert_eq!(run(&places, &make("dir", true)).unwrap().done, 1);
    assert!(scratch.path("a.txt").is_file() && scratch.path("dir").is_dir());
    assert!(
        run(&places, &make("a.txt", false))
            .unwrap_err()
            .contains("exists")
    );
    assert!(run(&places, &make("dir", true)).is_err());
}

#[test]
fn a_name_that_is_a_path_or_has_control_characters_is_refused() {
    let scratch = Scratch::new();
    let places = places(&scratch);
    for name in ["", ".", "..", "a/b", "../x", "a\u{7}b"] {
        let operation = Operation::Create {
            folder: scratch.root().into(),
            name: name.into(),
            is_folder: false,
        };
        assert!(run(&places, &operation).is_err(), "{name:?}");
    }
    assert_eq!(fs::read_dir(scratch.root()).unwrap().count(), 0);
}

#[test]
fn rename_changes_the_name_and_never_replaces_another() {
    let scratch = Scratch::new();
    scratch.file("a", "A");
    scratch.file("b", "B");
    let rename = |from: &str, to: &str| Operation::Rename {
        folder: scratch.root().into(),
        from: from.into(),
        to: to.into(),
    };
    let places = places(&scratch);
    assert_eq!(run(&places, &rename("a", "c")).unwrap().done, 1);
    assert_eq!(fs::read_to_string(scratch.path("c")).unwrap(), "A");
    let refused = run(&places, &rename("c", "b")).unwrap_err();
    assert!(refused.contains("exists"), "{refused}");
    assert_eq!(fs::read_to_string(scratch.path("b")).unwrap(), "B");
    assert!(scratch.path("c").exists());
    assert_eq!(run(&places, &rename("b", "b")).unwrap().done, 0);
    assert!(run(&places, &rename("b", "x/y")).is_err());
    assert!(run(&places, &rename("missing", "z")).is_err());
}

#[test]
fn delete_for_good_takes_away_files_trees_and_links_but_not_what_a_link_leads_to() {
    let scratch = Scratch::new();
    scratch.file("keep/inner.txt", "x");
    scratch.file("tree/deep/f", "y");
    std::os::unix::fs::symlink(scratch.path("keep"), scratch.path("link")).unwrap();
    scratch.file("plain", "z");
    let operation = Operation::Remove {
        folder: scratch.root().into(),
        targets: pinned(scratch.root(), &["tree", "link", "plain"]),
    };
    assert_eq!(run(&places(&scratch), &operation).unwrap().done, 3);
    assert!(!scratch.path("tree").exists() && !scratch.path("plain").exists());
    assert!(fs::symlink_metadata(scratch.path("link")).is_err());
    assert!(scratch.path("keep/inner.txt").exists());
}

#[test]
fn the_home_folder_and_what_holds_it_cannot_be_deleted_or_trashed() {
    let scratch = Scratch::new();
    scratch.file("home/doc", "x");
    let places = places(&scratch);
    let at = |folder: &std::path::Path, name: &str| (folder.to_path_buf(), pinned(folder, &[name]));
    for (folder, targets) in [at(scratch.root(), "home"), at(&scratch.path("home"), "doc")] {
        let remove = Operation::Remove {
            folder: folder.clone(),
            targets: targets.clone(),
        };
        let report = run(&places, &remove).unwrap();
        assert_eq!(report.done == 1, folder != scratch.root());
    }
    assert!(scratch.path("home").is_dir(), "the home survives");
    let trash = Operation::Trash {
        folder: scratch.root().into(),
        targets: pinned(scratch.root(), &["home"]),
    };
    let report = run(&places, &trash).unwrap();
    assert_eq!((report.done, report.failed), (0, 1));
    assert!(report.told[0].starts_with("home: "));
}

#[test]
fn what_fails_is_counted_and_told_while_the_rest_is_done() {
    let scratch = Scratch::new();
    scratch.file("one", "1");
    scratch.file("two", "2");
    let operation = Operation::Remove {
        folder: scratch.root().into(),
        targets: pinned(
            scratch.root(),
            &["one", "ghost", "two", "phantom", "spirit", "wraith"],
        ),
    };
    let report = run(&places(&scratch), &operation).unwrap();
    assert_eq!((report.done, report.failed), (2, 4));
    assert_eq!(report.told.len(), 3, "only the first are told");
    assert!(report.told[0].starts_with("ghost: "));
}

#[test]
fn an_operation_on_too_many_entries_is_refused_before_it_starts() {
    let scratch = Scratch::new();
    let many = (0..=MAX_TARGETS)
        .map(|n| Pinned {
            name: n.to_string(),
            pin: None,
        })
        .collect();
    let operation = Operation::Remove {
        folder: scratch.root().into(),
        targets: many,
    };
    assert!(
        run(&places(&scratch), &operation)
            .unwrap_err()
            .contains("too many")
    );
}

#[test]
fn an_operation_on_the_most_entries_is_done_and_each_is_told_apart() {
    let scratch = Scratch::new();
    let exact = (0..MAX_TARGETS)
        .map(|n| Pinned {
            name: n.to_string(),
            pin: None,
        })
        .collect();
    let operation = Operation::Remove {
        folder: scratch.root().into(),
        targets: exact,
    };
    let report = run(&places(&scratch), &operation).unwrap();
    assert_eq!((report.done, report.failed), (0, MAX_TARGETS));
}

#[test]
fn a_name_in_a_list_is_checked_like_any_other() {
    let scratch = Scratch::new();
    let operation = Operation::Remove {
        folder: scratch.path("sub"),
        targets: pinned(&scratch.path("sub"), &["../escape"]),
    };
    let report = run(&places(&scratch), &operation).unwrap();
    assert_eq!(report.failed, 1);
    assert_eq!(
        io::Error::from(NameProblem::NotOneStep).kind(),
        io::ErrorKind::InvalidInput
    );
}
