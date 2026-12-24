use std::ffi::OsString;
use std::path::Path;

use sysdeck_cli::{Rest, Spec, Version, Words, handle};

use super::*;

fn parsed(given: &[(&'static str, &str)]) -> Parsed<'static> {
    Parsed {
        given: given
            .iter()
            .map(|(long, value)| (*long, Some((*value).to_owned())))
            .collect(),
        rest: Vec::new(),
    }
}

/// Every path, in the order of the fields, to see what moved.
fn all(paths: &Paths) -> [&PathBuf; 8] {
    [
        &paths.repository,
        &paths.pin,
        &paths.key,
        &paths.recovery,
        &paths.volumes,
        &paths.exclude,
        &paths.restore_root,
        &paths.mount_root,
    ]
}

fn system() -> Paths {
    Paths::system(Path::new("/credentials"))
}

#[test]
fn each_of_the_four_changes_its_own_path_and_nothing_else() {
    // The place of each in `all`.
    for (long, at) in [("repository", 0), ("pin", 1), ("key", 2), ("recovery", 3)] {
        let start = system();
        let mut paths = system();
        apply(&parsed(&[(long, "/chosen")]), &mut paths);
        for (index, path) in all(&paths).into_iter().enumerate() {
            if index == at {
                assert_eq!(path, &PathBuf::from("/chosen"), "{long}");
            } else {
                assert_eq!(path, all(&start)[index], "{long} moved the path {index}");
            }
        }
    }
}

#[test]
fn none_given_leaves_the_paths_of_the_system() {
    let mut paths = system();
    apply(&parsed(&[]), &mut paths);
    assert_eq!(all(&paths), all(&system()));
}

#[test]
fn the_last_value_of_an_option_given_twice_wins() {
    let mut paths = system();
    apply(
        &parsed(&[("pin", "/first"), ("pin", "/second")]),
        &mut paths,
    );
    assert_eq!(paths.pin, PathBuf::from("/second"));
}

#[test]
fn a_value_that_starts_with_a_dash_is_a_value_and_not_an_option() {
    let args: Vec<OsString> = ["--key", "--pin", "--pin", "/p"]
        .iter()
        .map(OsString::from)
        .collect();
    let spec = Spec {
        name: "x",
        about: "x",
        usage: "",
        options: &[KEY, PIN],
        rest: Rest::Refuse,
        words: Words::EN,
        version: Version::HERE,
    };
    let parsed = handle(&spec, &args, &mut Vec::new(), &mut Vec::new()).unwrap();
    let mut paths = system();
    apply(&parsed, &mut paths);
    assert_eq!(paths.key, PathBuf::from("--pin"));
    assert_eq!(paths.pin, PathBuf::from("/p"));
}
