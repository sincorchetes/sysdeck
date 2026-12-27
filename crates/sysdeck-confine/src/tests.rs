use std::{fs, io::ErrorKind, path::PathBuf, process::Command};

use super::*;

pub(super) const CHILD: &str = "SYSDECK_CONFINE_TEST_FOLDER";
const THIS: &str = "tests::a_confined_process_writes_only_where_it_was_left_a_place";
const NOWHERE: &str = "tests::a_process_with_no_place_writes_nowhere";

pub(super) fn refused(error: std::io::Error) -> bool {
    error.kind() == ErrorKind::PermissionDenied
}

/// What the child does: confines itself to `a` and tries `a`, `b` and reading `b`.
fn child(root: PathBuf) {
    let (a, b) = (root.join("a"), root.join("b"));
    match confine(Some(&a)) {
        Ok(Confined::Not) => return println!("SKIPPED"),
        Ok(_) => {}
        Err(error) => panic!("{error}"),
    }
    fs::write(a.join("x"), b"in").unwrap();
    fs::create_dir(a.join("d")).unwrap();
    fs::remove_file(a.join("x")).unwrap();
    assert!(refused(fs::write(b.join("y"), b"out").unwrap_err()));
    assert!(refused(fs::create_dir(b.join("d")).unwrap_err()));
    assert!(refused(fs::remove_file(b.join("keep")).unwrap_err()));
    assert!(refused(fs::File::create(b.join("keep")).unwrap_err()));
    assert_eq!(fs::read(b.join("keep")).unwrap(), b"kept");
    println!("CONFINED");
}

/// What the child does with no place left: not even `a` can be written.
fn child_with_no_place(root: PathBuf) {
    let a = root.join("a");
    match confine(None) {
        Ok(Confined::Not) => return println!("SKIPPED"),
        Ok(_) => {}
        Err(error) => panic!("{error}"),
    }
    assert!(refused(fs::write(a.join("x"), b"in").unwrap_err()));
    assert_eq!(fs::read(root.join("b/keep")).unwrap(), b"kept");
    println!("CONFINED");
}

/// Confining changes the process for good, so the test runs itself again as the child.
pub(super) fn in_a_child(test: &str, root_label: &str) -> String {
    let root = std::env::temp_dir().join(format!(
        "sysdeck-confine-{root_label}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("a")).unwrap();
    fs::create_dir_all(root.join("b")).unwrap();
    fs::create_dir_all(root.join("c")).unwrap();
    fs::write(root.join("b/keep"), b"kept").unwrap();
    let out = Command::new(std::env::current_exe().unwrap())
        .args([test, "--exact", "--nocapture", "--test-threads=1"])
        .env(CHILD, &root)
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&root);
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    said
}

/// A kernel that has Landlock must have confined it; one that has none may skip.
pub(super) fn expected() -> &'static str {
    let has =
        fs::read_to_string("/sys/kernel/security/lsm").is_ok_and(|list| list.contains("landlock"));
    if has { "CONFINED" } else { "SKIPPED" }
}

#[test]
fn a_confined_process_writes_only_where_it_was_left_a_place() {
    if let Some(root) = std::env::var_os(CHILD) {
        return child(PathBuf::from(root));
    }
    assert!(in_a_child(THIS, "folder").contains(expected()));
}

#[test]
fn a_process_with_no_place_writes_nowhere() {
    if let Some(root) = std::env::var_os(CHILD) {
        return child_with_no_place(PathBuf::from(root));
    }
    assert!(in_a_child(NOWHERE, "none").contains(expected()));
}

#[test]
fn a_folder_that_is_not_there_is_an_error_and_nothing_is_confined() {
    let gone = std::env::temp_dir().join("sysdeck-confine-not-there");
    assert!(confine(Some(&gone)).is_err());
}

#[test]
fn the_journal_says_how_far_it_went() {
    assert_eq!(
        say(&Ok(Confined::Fully), true),
        "it can write only in its own folder"
    );
    assert_eq!(say(&Ok(Confined::Fully), false), "it can write nowhere");
    assert!(say(&Ok(Confined::Partly), true).ends_with("as far as this kernel's Landlock goes"));
    assert!(say(&Ok(Confined::Partly), false).starts_with("it can write nowhere"));
    assert!(say(&Ok(Confined::Not), true).starts_with("this kernel has no Landlock"));
    let error = confine(Some(
        &std::env::temp_dir().join("sysdeck-confine-not-there"),
    ))
    .unwrap_err();
    assert!(say(&Err(error), true).starts_with("it could not confine itself ("));
}

#[test]
fn a_folder_that_is_not_there_stops_the_service_and_says_why() {
    let gone = std::env::temp_dir().join("sysdeck-confine-not-there");
    let stopped = confine_or_stop(Some(&gone)).unwrap_err().to_string();
    assert!(
        stopped.starts_with("it could not confine itself ("),
        "{stopped}"
    );
}
