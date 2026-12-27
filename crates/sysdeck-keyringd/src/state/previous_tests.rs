//! The file from before a change (`.bak`): kept after an ordinary change, taken away after a
//! change of the ways in, since it still opens with the password that was changed or removed.

use std::{fs, path::Path, time::Instant};

use sysdeck_vault::{Kind, crypto::Params};

use super::{State, tests::fields};

const LIGHT: Params = Params {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};
const PASSWORD: &[u8] = b"correct horse";

/// A keyring that was made and written once more, so that it has a file from before.
fn with_a_file_from_before(dir: &Path) -> (State, Instant) {
    let now = Instant::now();
    let mut state = State::in_folder(dir).unwrap().with_params(LIGHT);
    state.create(PASSWORD, now).unwrap();
    state
        .add(Kind::Password, fields("mail", "secret"), 1, now)
        .unwrap();
    assert!(kept(dir), "an ordinary change keeps the file from before");
    (state, now)
}

/// Whether there is a file from before in the folder.
fn kept(dir: &Path) -> bool {
    fs::read_dir(dir)
        .unwrap()
        .flatten()
        .any(|entry| entry.file_name().to_string_lossy().ends_with(".bak"))
}

#[test]
fn a_new_password_takes_away_the_file_that_the_old_one_still_opened() {
    let dir = sysdeck_testutil::TempDir::new("keyringd-previous-own");
    let (mut state, now) = with_a_file_from_before(dir.path());

    state.set_password(b"a new password", now).unwrap();

    assert!(!kept(dir.path()));
    // And the next ordinary change keeps one again: it has the new ways in.
    state
        .add(Kind::Password, fields("bank", "secret"), 2, now)
        .unwrap();
    assert!(kept(dir.path()));
}

#[test]
fn giving_and_taking_away_the_login_slot_take_the_file_from_before_away() {
    let dir = sysdeck_testutil::TempDir::new("keyringd-previous-login");
    let (mut state, now) = with_a_file_from_before(dir.path());

    state.set_login_slot(b"the login password", now).unwrap();
    assert!(!kept(dir.path()));

    state
        .add(Kind::Password, fields("bank", "secret"), 2, now)
        .unwrap();
    assert!(kept(dir.path()));
    state.remove_login_slot(now).unwrap();
    assert!(!kept(dir.path()));
}
