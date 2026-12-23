//! The program as the timer starts it: the environment says where, and what comes out is an index.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use sysdeck_finder_index::{FILE_NAME, load};
use sysdeck_testutil::TempDir;

fn make(home: &Path, file: &str) {
    let path = home.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, "x").unwrap();
}

fn run(home: Option<&Path>, state: Option<&Path>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_sysdeck-finder-scan"));
    command.env_clear();
    if let Some(home) = home {
        command.env("HOME", home);
    }
    if let Some(state) = state {
        command.env("XDG_STATE_HOME", state);
    }
    command.output().unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn index_of(state: &Path) -> PathBuf {
    state.join("sysdeck").join("finder").join(FILE_NAME)
}

#[test]
fn a_home_becomes_an_index_in_the_state_folder_and_nothing_else_is_left() {
    let dir = TempDir::new("finder-program");
    let home = fs::canonicalize(dir.path()).unwrap().join("home");
    make(&home, "Documents/report.txt");
    make(&home, "notes.md");
    make(&home, ".cache/big.bin");
    let state = fs::canonicalize(dir.path()).unwrap().join("state");
    let output = run(Some(&home), Some(&state));
    assert!(output.status.success(), "{}", stderr(&output));
    let index = load(&index_of(&state)).unwrap();
    let mut paths: Vec<_> = index.entries.iter().map(|e| e.path.as_str()).collect();
    paths.sort_unstable();
    assert_eq!(paths, ["Documents", "Documents/report.txt", "notes.md"]);
    assert!(!index.partial);
    let folder = state.join("sysdeck").join("finder");
    let names: Vec<_> = fs::read_dir(&folder)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, [FILE_NAME]);
    let mode = fs::metadata(&folder).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
    let said = stderr(&output);
    assert!(said.contains("3 names, 0 skipped"), "{said}");
    assert!(said.contains("sysdeck-finder-scan:"), "{said}");
}

#[test]
fn it_says_whether_it_could_confine_itself_and_goes_on_either_way() {
    let dir = TempDir::new("finder-program");
    let home = fs::canonicalize(dir.path()).unwrap().join("home");
    make(&home, "a");
    let output = run(Some(&home), Some(&dir.path().join("state")));
    assert!(output.status.success(), "{}", stderr(&output));
    let said = stderr(&output);
    assert!(
        said.contains("write only in its own folder")
            || said.contains("no Landlock")
            || said.contains("as far as this kernel"),
        "{said}"
    );
}

#[test]
fn a_second_pass_replaces_the_index_and_sees_what_changed() {
    let dir = TempDir::new("finder-program");
    let base = fs::canonicalize(dir.path()).unwrap();
    let (home, state) = (base.join("home"), base.join("state"));
    make(&home, "first.txt");
    assert!(run(Some(&home), Some(&state)).status.success());
    fs::remove_file(home.join("first.txt")).unwrap();
    make(&home, "second.txt");
    assert!(run(Some(&home), Some(&state)).status.success());
    let index = load(&index_of(&state)).unwrap();
    let paths: Vec<_> = index.entries.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(paths, ["second.txt"]);
}

#[test]
fn without_a_state_variable_the_index_goes_under_the_home() {
    let dir = TempDir::new("finder-program");
    let home = fs::canonicalize(dir.path()).unwrap().join("home");
    make(&home, "a.txt");
    assert!(run(Some(&home), None).status.success());
    let index = load(&index_of(&home.join(".local").join("state"))).unwrap();
    assert!(index.entries.iter().any(|e| e.path == "a.txt"));
}

#[test]
fn a_home_that_is_not_there_is_a_failure_that_says_so_and_makes_no_folder() {
    let dir = TempDir::new("finder-program");
    let base = fs::canonicalize(dir.path()).unwrap();
    let state = base.join("state");
    let output = run(Some(&base.join("nobody")), Some(&state));
    assert!(!output.status.success());
    assert!(stderr(&output).starts_with("sysdeck-finder-scan:"));
    assert!(!state.exists());
}

#[test]
fn a_home_that_is_not_a_directory_is_a_failure() {
    let dir = TempDir::new("finder-program");
    let base = fs::canonicalize(dir.path()).unwrap();
    fs::write(base.join("file"), "x").unwrap();
    let output = run(Some(&base.join("file")), Some(&base.join("state")));
    assert!(!output.status.success());
}

#[test]
fn no_home_or_one_that_is_relative_is_a_failure_before_anything_is_touched() {
    let dir = TempDir::new("finder-program");
    let state = fs::canonicalize(dir.path()).unwrap().join("state");
    for home in [None, Some(Path::new("relative/home"))] {
        let output = run(home, Some(&state));
        assert!(!output.status.success(), "{home:?}");
        assert!(stderr(&output).contains("HOME"), "{}", stderr(&output));
    }
    assert!(!state.exists());
}
