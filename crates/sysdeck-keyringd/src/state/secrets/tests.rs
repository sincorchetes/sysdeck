use std::{collections::BTreeMap, fs, path::PathBuf, time::Instant};

use sysdeck_vault::crypto::Params;
use zeroize::Zeroizing;

use super::*;
use crate::{
    grants::Grants,
    state::{Fields, State},
};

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

fn fields(name: &str, secret: &str) -> Fields {
    Fields {
        name: name.to_owned(),
        attributes: BTreeMap::from([("user".to_owned(), "ana".to_owned())]),
        secret: Zeroizing::new(secret.to_owned()),
        notes: Zeroizing::default(),
    }
}

fn vault_with_every_kind(label: &str) -> (State, Scratch, [String; 5]) {
    let dir = std::env::temp_dir().join(format!("sysdeck-shared-{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let mut state = State::in_folder(&dir).unwrap().with_params(LIGHT);
    let now = Instant::now();
    state.create(b"correct horse", now).unwrap();
    let mut ids = Vec::new();
    for (kind, secret) in [
        (Kind::Password, "p"),
        (Kind::Secret, "s"),
        (Kind::Totp, "JBSWY3DPEHPK3PXP"),
        (Kind::Network, "{}"),
    ] {
        ids.push(
            state
                .add(kind, fields(kind.name(), secret), 5, now)
                .unwrap(),
        );
    }
    state.set_grants(&Grants::default(), 1, now).unwrap();
    let grants = state
        .vault(now)
        .unwrap()
        .entries()
        .last()
        .unwrap()
        .id
        .clone();
    ids.push(grants);
    (state, Scratch(dir), ids.try_into().unwrap())
}

#[test]
fn only_passwords_and_secrets_are_shown() {
    let (state, _scratch, ids) = vault_with_every_kind("kinds");
    let shown: Vec<String> = state
        .shared_entries()
        .unwrap()
        .into_iter()
        .map(|detail| detail.item.id)
        .collect();
    assert_eq!(shown, [ids[0].clone(), ids[1].clone()]);
}

#[test]
fn one_entry_is_found_by_its_id_and_the_others_are_missing() {
    let (state, _scratch, ids) = vault_with_every_kind("one");
    let found = state.shared_entry(&ids[0]).unwrap();
    assert_eq!(found.item.name, "password");
    assert_eq!((found.created, found.changed), (5, 5));
    assert_eq!(found.item.attributes["user"], "ana");
    for hidden in &ids[2..] {
        assert!(matches!(state.shared_entry(hidden), Err(Error::Missing)));
    }
    assert!(matches!(state.shared_entry("nope"), Err(Error::Missing)));
}

#[test]
fn a_locked_vault_shows_nothing() {
    let (mut state, _scratch, ids) = vault_with_every_kind("locked");
    state.lock();
    assert!(matches!(state.shared_entries(), Err(Error::Locked)));
    assert!(matches!(state.shared_entry(&ids[0]), Err(Error::Locked)));
}
