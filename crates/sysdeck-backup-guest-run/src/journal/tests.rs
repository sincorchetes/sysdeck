#![allow(clippy::unwrap_used)]

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};

use sysdeck_testutil::TempDir;

use super::*;

fn folder() -> (TempDir, StateDir) {
    let dir = TempDir::new("guest-run-journal");
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let state = StateDir::open(dir.path()).unwrap();
    (dir, state)
}

fn uuid(n: u128) -> DomainUuid {
    DomainUuid::from_bytes(n.to_be_bytes()).unwrap()
}

#[test]
fn the_names_are_the_id_of_the_run_and_a_suffix() {
    assert_eq!(file(RunId::new(0xab), FROZEN), "00000000000000ab.frozen");
    assert_eq!(file(RunId::new(0xab), LOCK), "00000000000000ab.lock");
}

#[test]
fn what_may_be_frozen_is_written_whole_and_read_back() {
    let (dir, state) = folder();
    let journal = Journal::new(&state, RunId::new(0xab));
    assert_eq!(journal.read(), Ok(None));
    journal.record(&[uuid(1), uuid(2)]).unwrap();
    let path = dir.path().join("00000000000000ab.frozen");
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "frozen=00000000-0000-0000-0000-000000000001\nfrozen=00000000-0000-0000-0000-000000000002\n"
    );
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(journal.read(), Ok(Some(vec![uuid(1), uuid(2)])));
    journal.record(&[uuid(2)]).unwrap();
    assert_eq!(journal.read(), Ok(Some(vec![uuid(2)])));
}

#[test]
fn an_empty_list_is_no_file_and_removing_what_is_not_there_is_no_error() {
    let (dir, state) = folder();
    let journal = Journal::new(&state, RunId::new(0xab));
    journal.record(&[]).unwrap();
    journal.record(&[uuid(1)]).unwrap();
    journal.record(&[]).unwrap();
    assert!(!dir.path().join("00000000000000ab.frozen").exists());
    journal.record(&[]).unwrap();
}

#[test]
fn a_journal_that_is_not_the_text_of_one_is_unreadable_and_a_missing_one_is_not() {
    let (dir, state) = folder();
    let journal = Journal::new(&state, RunId::new(0xab));
    let path = dir.path().join("00000000000000ab.frozen");
    for text in [
        "garbage\n".to_owned(),
        "frozen=00000000-0000-0000-0000-00000000000G\n".to_owned(),
        "frozen=00000000-0000-0000-0000-000000000001\nfrozen=00000000-0000-0000-0000-000000000001\n".to_owned(),
        "frozen=00000000-0000-0000-0000-000000000001\r\n".to_owned(),
        "x".repeat(MAX_FROZEN_BYTES + 1),
    ] {
        fs::write(&path, &text).unwrap();
        assert_eq!(journal.read(), Err(Unreadable), "{text:?}");
    }
    fs::remove_file(&path).unwrap();
    assert_eq!(journal.read(), Ok(None));
}

#[test]
fn a_journal_that_is_a_link_or_a_folder_is_unreadable_and_a_link_is_not_followed() {
    let (dir, state) = folder();
    let journal = Journal::new(&state, RunId::new(0xab));
    let path = dir.path().join("00000000000000ab.frozen");
    let victim = dir.path().join("victim");
    fs::write(&victim, "frozen=00000000-0000-0000-0000-000000000001\n").unwrap();
    symlink(&victim, &path).unwrap();
    assert_eq!(journal.read(), Err(Unreadable));
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert_eq!(journal.read(), Err(Unreadable));
}

#[test]
fn the_lock_of_a_run_is_held_while_it_lives_and_one_run_has_one() {
    let (dir, state) = folder();
    let journal = Journal::new(&state, RunId::new(0xab));
    let held = journal.hold().unwrap();
    assert!(dir.path().join("00000000000000ab.lock").exists());
    assert_eq!(
        Journal::new(&state, RunId::new(0xab)).hold().err(),
        Some(FsError::Busy)
    );
    assert!(Journal::new(&state, RunId::new(0xac)).hold().is_ok());
    drop(held);
    assert!(journal.hold().is_ok());
}

#[test]
fn a_journal_that_cannot_be_removed_is_an_error_and_not_a_journal_that_is_gone() {
    // Root removes anything; a folder that its owner cannot write in refuses it.
    if rustix::process::geteuid().as_raw() == 0 {
        return;
    }
    let (dir, state) = folder();
    let journal = Journal::new(&state, RunId::new(0xab));
    journal.record(&[uuid(1)]).unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o500)).unwrap();
    assert!(matches!(journal.record(&[]), Err(FsError::Io(_))));
    assert!(dir.path().join("00000000000000ab.frozen").exists());
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    journal.record(&[]).unwrap();
}
