use std::{fs, path::PathBuf, time::Instant};

use sysdeck_vault::crypto::Params;

use super::*;
use sysdeck_core::keyring::prompt::Action;

use crate::{grants::Standing, peer::Program};

const LIGHT: Params = Params {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn open(label: &str) -> (State, Scratch) {
    let dir = std::env::temp_dir().join(format!("sysdeck-grants-{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let mut state = State::in_folder(&dir).unwrap().with_params(LIGHT);
    state.create(b"correct horse", Instant::now()).unwrap();
    (state, Scratch(dir))
}

fn program() -> Program {
    Program {
        exe: "/usr/bin/secret-tool".to_owned(),
        hash: "ab".repeat(32),
    }
}

#[test]
fn a_new_vault_has_no_grants() {
    let (mut state, _scratch) = open("none");
    assert!(state.grants(Instant::now()).unwrap().is_empty());
}

#[test]
fn what_is_granted_is_there_after_the_vault_is_locked_and_opened_again() {
    let (mut state, _scratch) = open("kept");
    let now = Instant::now();
    let mut grants = state.grants(now).unwrap();
    grants
        .set(program(), Action::Read, Standing::Always)
        .unwrap();
    state.set_grants(&grants, 1_700_000_000, now).unwrap();
    state.lock();
    state.unlock(b"correct horse", now).unwrap();
    let grants = state.grants(now).unwrap();
    assert_eq!(
        grants.standing(&program(), Action::Read),
        Some(Standing::Always)
    );
}

#[test]
fn keeping_the_list_again_changes_the_one_entry_and_does_not_add_another() {
    let (mut state, _scratch) = open("one");
    let now = Instant::now();
    let mut grants = Grants::default();
    for standing in [Standing::Always, Standing::Never] {
        grants.set(program(), Action::Read, standing).unwrap();
        state.set_grants(&grants, 1, now).unwrap();
    }
    let held = state
        .vault(now)
        .unwrap()
        .entries()
        .iter()
        .filter(|entry| is_grants(entry))
        .count();
    assert_eq!(held, 1);
    assert_eq!(
        state
            .grants(now)
            .unwrap()
            .standing(&program(), Action::Read),
        Some(Standing::Never)
    );
}

#[test]
fn the_entry_is_not_listed_and_is_the_only_one_the_vault_has() {
    let (mut state, _scratch) = open("hidden");
    let now = Instant::now();
    state.set_grants(&Grants::default(), 1, now).unwrap();
    assert!(state.list().unwrap().is_empty());
    assert_eq!(state.vault(now).unwrap().entries().len(), 1);
}

#[test]
fn a_list_that_cannot_be_read_is_an_empty_one() {
    let (mut state, _scratch) = open("broken");
    let now = Instant::now();
    let fields = Fields {
        name: NAME.to_owned(),
        attributes: BTreeMap::from([(INTERNAL.to_owned(), GRANTS.to_owned())]),
        secret: Zeroizing::new("not a list".to_owned()),
        notes: Zeroizing::default(),
    };
    state.add(Kind::Secret, fields, 1, now).unwrap();
    assert!(state.grants(now).unwrap().is_empty());
}

#[test]
fn an_entry_of_another_kind_with_the_same_mark_is_not_the_list() {
    let (mut state, _scratch) = open("kind");
    let now = Instant::now();
    let mut forged = Grants::default();
    forged
        .set(program(), Action::Read, Standing::Always)
        .unwrap();
    let fields = Fields {
        name: NAME.to_owned(),
        attributes: BTreeMap::from([(INTERNAL.to_owned(), GRANTS.to_owned())]),
        secret: Zeroizing::new(forged.to_text()),
        notes: Zeroizing::default(),
    };
    state.add(Kind::Password, fields, 1, now).unwrap();
    assert!(state.grants(now).unwrap().is_empty());
}

#[test]
fn a_locked_vault_has_no_grants_to_read_or_write() {
    let (mut state, _scratch) = open("locked");
    state.lock();
    let now = Instant::now();
    assert!(matches!(state.grants(now), Err(Error::Locked)));
    assert!(matches!(
        state.set_grants(&Grants::default(), 1, now),
        Err(Error::Locked)
    ));
}
