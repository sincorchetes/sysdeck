use std::fs;

use sysdeck_vault::crypto::Params;

use super::*;

const LIGHT: Params = Params {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};
const PASSWORD: &[u8] = b"correct horse";
const SECOND: Duration = Duration::from_secs(1);

/// A folder of the test, removed when it ends, also when it fails.
struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("sysdeck-keyringd-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Self(dir)
    }

    fn state(&self) -> State {
        State::in_folder(&self.0).unwrap().with_params(LIGHT)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fields(name: &str, secret: &str) -> Fields {
    Fields {
        name: name.into(),
        attributes: BTreeMap::from([("user".to_owned(), "ana".to_owned())]),
        secret: Zeroizing::new(secret.into()),
        notes: Zeroizing::new("a note".into()),
    }
}

fn unlocked(scratch: &Scratch) -> (State, Instant) {
    let now = Instant::now();
    let mut state = scratch.state();
    state.create(PASSWORD, now).unwrap();
    (state, now)
}

#[test]
fn a_new_keyring_has_no_vault_and_is_locked() {
    let scratch = Scratch::new("new");
    let state = scratch.state();
    assert!(!state.exists() && !state.is_unlocked());
}

#[test]
fn making_the_vault_leaves_it_unlocked_and_only_once() {
    let scratch = Scratch::new("create");
    let (mut state, now) = unlocked(&scratch);
    assert!(state.exists() && state.is_unlocked());
    assert!(matches!(
        state.create(PASSWORD, now),
        Err(Error::VaultExists)
    ));
}

#[test]
fn unlocking_needs_the_vault_and_the_password() {
    let scratch = Scratch::new("unlock");
    let now = Instant::now();
    let mut state = scratch.state();
    assert!(matches!(state.unlock(PASSWORD, now), Err(Error::NoVault)));
    state.create(PASSWORD, now).unwrap();
    state.lock();
    assert!(matches!(state.unlock(b"wrong", now), Err(Error::Password)));
    assert!(!state.is_unlocked());
    state.unlock(PASSWORD, now).unwrap();
    assert!(state.is_unlocked());
}

#[test]
fn a_locked_keyring_lists_and_reads_nothing_and_changes_nothing() {
    let scratch = Scratch::new("locked");
    let (mut state, now) = unlocked(&scratch);
    let id = state
        .add(Kind::Password, fields("bank", "s3cret"), 10, now)
        .unwrap();
    state.lock();
    assert!(matches!(state.list(), Err(Error::Locked)));
    assert!(matches!(state.secret(&id, now), Err(Error::Locked)));
    assert!(matches!(state.notes(&id, now), Err(Error::Locked)));
    assert!(matches!(state.code(&id, 0), Err(Error::Locked)));
    assert!(matches!(
        state.add(Kind::Password, fields("x", "y"), 1, now),
        Err(Error::Locked)
    ));
    assert!(matches!(
        state.change(&id, fields("x", "y"), 1, now),
        Err(Error::Locked)
    ));
    assert!(matches!(state.delete(&id, now), Err(Error::Locked)));
    assert!(matches!(
        state.set_password(b"new password", now),
        Err(Error::Locked)
    ));
}

#[test]
fn what_is_added_is_listed_without_its_secret_and_read_by_its_id() {
    let scratch = Scratch::new("add");
    let (mut state, now) = unlocked(&scratch);
    let id = state
        .add(Kind::Password, fields("bank", "s3cret"), 10, now)
        .unwrap();
    let list = state.list().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(
        (list[0].id.as_str(), list[0].name.as_str()),
        (id.as_str(), "bank")
    );
    assert_eq!(list[0].attributes["user"], "ana");
    assert_eq!(state.secret(&id, now).unwrap().as_str(), "s3cret");
    assert_eq!(state.notes(&id, now).unwrap().as_str(), "a note");
}

#[test]
fn what_is_added_is_still_there_after_locking_and_unlocking() {
    let scratch = Scratch::new("persist");
    let (mut state, now) = unlocked(&scratch);
    let id = state
        .add(Kind::Password, fields("bank", "s3cret"), 10, now)
        .unwrap();
    drop(state);
    let mut again = scratch.state();
    again.unlock(PASSWORD, now).unwrap();
    assert_eq!(again.secret(&id, now).unwrap().as_str(), "s3cret");
}

#[test]
fn changing_replaces_and_the_kind_stays() {
    let scratch = Scratch::new("change");
    let (mut state, now) = unlocked(&scratch);
    let id = state
        .add(Kind::Password, fields("bank", "old"), 10, now)
        .unwrap();
    state.change(&id, fields("bank 2", "new"), 20, now).unwrap();
    assert_eq!(state.secret(&id, now).unwrap().as_str(), "new");
    assert_eq!(state.list().unwrap()[0].name, "bank 2");
    assert_eq!(state.list().unwrap()[0].kind, Kind::Password);
    assert!(matches!(
        state.change("0".repeat(32).as_str(), fields("x", "y"), 30, now),
        Err(Error::Missing)
    ));
}

#[test]
fn deleting_takes_it_out_for_good() {
    let scratch = Scratch::new("delete");
    let (mut state, now) = unlocked(&scratch);
    let id = state
        .add(Kind::Password, fields("bank", "s3cret"), 10, now)
        .unwrap();
    state.delete(&id, now).unwrap();
    assert!(state.list().unwrap().is_empty());
    assert!(matches!(state.delete(&id, now), Err(Error::Missing)));
}

#[test]
fn an_entry_outside_the_limits_is_refused_and_nothing_changes() {
    let scratch = Scratch::new("invalid");
    let (mut state, now) = unlocked(&scratch);
    assert!(matches!(
        state.add(Kind::Password, fields("", "x"), 1, now),
        Err(Error::Invalid(_))
    ));
    assert!(state.list().unwrap().is_empty());
}

#[test]
fn a_failed_write_changes_nothing_in_memory() {
    let scratch = Scratch::new("write");
    let (mut state, now) = unlocked(&scratch);
    let file = state.file.clone();
    fs::create_dir(file.with_extension("vault.bak")).unwrap();
    fs::write(file.with_extension("vault.bak").join("x"), b"").unwrap();
    assert!(matches!(
        state.add(Kind::Password, fields("bank", "s3cret"), 1, now),
        Err(Error::Store(_))
    ));
    assert!(state.list().unwrap().is_empty());
}

#[test]
fn the_code_of_a_one_time_entry_is_made_in_the_service() {
    let scratch = Scratch::new("totp");
    let (mut state, now) = unlocked(&scratch);
    let totp = fields("mail", "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
    let id = state.add(Kind::Totp, totp, 10, now).unwrap();
    let (code, left) = state.code(&id, 59).unwrap();
    assert_eq!((code.as_str(), left), ("287082", 1));
    let other = state
        .add(Kind::Password, fields("bank", "x"), 10, now)
        .unwrap();
    assert!(matches!(state.code(&other, 59), Err(Error::Missing)));
}

#[test]
fn a_new_password_opens_and_the_old_one_does_not() {
    let scratch = Scratch::new("password");
    let (mut state, now) = unlocked(&scratch);
    state.set_password(b"a new password", now).unwrap();
    state.lock();
    assert!(matches!(state.unlock(PASSWORD, now), Err(Error::Password)));
    state.unlock(b"a new password", now).unwrap();
}

#[test]
fn it_locks_when_nothing_was_asked_for_the_time() {
    let scratch = Scratch::new("idle");
    let (mut state, now) = unlocked(&scratch);
    let limit = 10 * SECOND;
    assert!(!state.lock_if_idle(now + 9 * SECOND, limit));
    assert!(state.is_unlocked());
    assert!(state.lock_if_idle(now + 10 * SECOND, limit));
    assert!(!state.is_unlocked());
    assert!(!state.lock_if_idle(now + 99 * SECOND, limit));
}

#[test]
fn asking_starts_the_wait_again() {
    let scratch = Scratch::new("touch");
    let (mut state, now) = unlocked(&scratch);
    let limit = 10 * SECOND;
    state.touch(now + 8 * SECOND);
    assert!(!state.lock_if_idle(now + 15 * SECOND, limit));
    assert_eq!(state.due_in(now + 15 * SECOND, limit), Some(3 * SECOND));
    assert_eq!(state.due_in(now + 99 * SECOND, limit), Some(Duration::ZERO));
}

#[test]
fn a_locked_keyring_has_nothing_due() {
    let scratch = Scratch::new("due");
    let mut state = scratch.state();
    assert_eq!(state.due_in(Instant::now(), SECOND), None);
    state.lock();
    assert_eq!(state.due_in(Instant::now(), SECOND), None);
}

#[test]
fn listing_and_the_codes_do_not_count_as_somebody_using_it() {
    let scratch = Scratch::new("passive");
    let (mut state, now) = unlocked(&scratch);
    let totp = fields("mail", "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
    let id = state.add(Kind::Totp, totp, 10, now).unwrap();
    let limit = 10 * SECOND;
    state.list().unwrap();
    state.code(&id, 59).unwrap();
    assert!(state.lock_if_idle(now + 10 * SECOND, limit));
}

#[test]
fn touching_a_locked_keyring_does_nothing() {
    let scratch = Scratch::new("touchlocked");
    let mut state = scratch.state();
    state.touch(Instant::now());
    assert!(!state.is_unlocked());
}
