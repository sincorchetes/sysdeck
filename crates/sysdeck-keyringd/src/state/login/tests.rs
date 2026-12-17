use std::fs;

use sysdeck_vault::crypto::Params;

use super::*;

const LIGHT: Params = Params {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};
const OLD: &str = "the old login password";
const NEW: &str = "the new login password";
const OWN: &str = "a password of its own";
const MINUTE: Duration = Duration::from_secs(60);

/// A folder of the test, removed when it ends, also when it fails.
struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scratch(label: &str) -> (Scratch, State) {
    let dir = std::env::temp_dir().join(format!(
        "sysdeck-keyringd-login-{label}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    let state = State::in_folder(&dir).unwrap().with_params(LIGHT);
    (Scratch(dir), state)
}

/// A vault made with the login password, locked.
fn with_login(label: &str) -> (Scratch, State, Instant) {
    let (scratch, mut state) = scratch(label);
    let now = Instant::now();
    state
        .create_with(SlotKind::Login, OLD.as_bytes(), now)
        .unwrap();
    state.lock();
    (scratch, state, now)
}

#[test]
fn with_no_vault_there_are_no_slots_and_nothing_to_open() {
    let (_scratch, mut state) = scratch("none");
    assert_eq!(state.slots().unwrap(), []);
    assert!(matches!(
        state.unlock_with_login(OLD, Instant::now()),
        Err(Error::NoVault)
    ));
}

#[test]
fn a_vault_made_with_the_login_password_opens_with_it() {
    let (_scratch, mut state, now) = with_login("opens");
    assert_eq!(state.slots().unwrap(), [SlotKind::Login]);
    state.unlock_with_login(OLD, now).unwrap();
    assert!(state.is_unlocked());
    // Open already: nothing is done, whatever the password.
    state.unlock_with_login("anything", now).unwrap();
    assert!(state.is_unlocked() && !state.login_changed(now));
}

#[test]
fn a_wrong_password_with_a_login_slot_is_remembered_and_opens_nothing() {
    let (_scratch, mut state, now) = with_login("wrong");
    assert!(matches!(
        state.unlock_with_login(NEW, now),
        Err(Error::Password)
    ));
    assert!(!state.is_unlocked());
    assert!(state.login_changed(now));
}

#[test]
fn the_next_opening_writes_the_remembered_password_into_the_login_slot() {
    let (_scratch, mut state, now) = with_login("adopt");
    let _ = state.unlock_with_login(NEW, now);
    // The user types the previous password once.
    state.unlock(OLD.as_bytes(), now).unwrap();
    assert!(!state.login_changed(now), "it was used");
    state.lock();
    state.unlock_with_login(NEW, now).unwrap();
    assert!(state.is_unlocked());
    state.lock();
    assert!(matches!(
        state.unlock(OLD.as_bytes(), now),
        Err(Error::Password)
    ));
}

#[test]
fn it_is_written_when_the_vault_is_opened_with_any_other_way_in_too() {
    let (_scratch, mut state) = scratch("other");
    let now = Instant::now();
    state
        .create_with(SlotKind::Login, OLD.as_bytes(), now)
        .unwrap();
    state.set_password(OWN.as_bytes(), now).unwrap();
    state.lock();
    let _ = state.unlock_with_login(NEW, now);
    state.unlock(OWN.as_bytes(), now).unwrap();
    state.lock();
    state.unlock_with_login(NEW, now).unwrap();
    assert_eq!(state.slots().unwrap(), [SlotKind::Login, SlotKind::Own]);
}

#[test]
fn a_password_that_waited_too_long_is_forgotten_and_not_written() {
    let (_scratch, mut state, now) = with_login("old");
    let _ = state.unlock_with_login(NEW, now);
    assert!(state.login_changed(now + REMEMBERED_FOR - MINUTE));
    assert!(!state.login_changed(now + REMEMBERED_FOR));
    state.unlock(OLD.as_bytes(), now + REMEMBERED_FOR).unwrap();
    state.lock();
    assert!(matches!(
        state.unlock_with_login(NEW, now + REMEMBERED_FOR),
        Err(Error::Password)
    ));
}

#[test]
fn locking_forgets_it() {
    let (_scratch, mut state, now) = with_login("lock");
    let _ = state.unlock_with_login(NEW, now);
    state.lock();
    assert!(!state.login_changed(now));
    state.unlock(OLD.as_bytes(), now).unwrap();
    state.lock();
    assert!(matches!(
        state.unlock_with_login(NEW, now),
        Err(Error::Password)
    ));
}

#[test]
fn a_vault_with_no_login_slot_remembers_nothing_and_never_gets_one() {
    let (_scratch, mut state) = scratch("noslot");
    let now = Instant::now();
    state.create(OWN.as_bytes(), now).unwrap();
    state.lock();
    assert!(matches!(
        state.unlock_with_login(NEW, now),
        Err(Error::Password)
    ));
    assert!(!state.login_changed(now));
    state.unlock(OWN.as_bytes(), now).unwrap();
    assert_eq!(state.slots().unwrap(), [SlotKind::Own]);
    state.lock();
    assert!(matches!(
        state.unlock_with_login(NEW, now),
        Err(Error::Password)
    ));
}

#[test]
fn a_login_slot_is_added_and_changed_and_taken_away() {
    let (_scratch, mut state) = scratch("slot");
    let now = Instant::now();
    state.create(OWN.as_bytes(), now).unwrap();
    state.set_login_slot(OLD.as_bytes(), now).unwrap();
    assert_eq!(state.slots().unwrap(), [SlotKind::Own, SlotKind::Login]);
    state.lock();
    state.unlock_with_login(OLD, now).unwrap();
    state.set_login_slot(NEW.as_bytes(), now).unwrap();
    state.lock();
    assert!(matches!(
        state.unlock(OLD.as_bytes(), now),
        Err(Error::Password)
    ));
    state.unlock(NEW.as_bytes(), now).unwrap();
    state.remove_login_slot(now).unwrap();
    assert_eq!(state.slots().unwrap(), [SlotKind::Own]);
    state.lock();
    assert!(matches!(
        state.unlock(NEW.as_bytes(), now),
        Err(Error::Password)
    ));
}

#[test]
fn the_last_way_in_stays_and_what_is_not_there_is_missing() {
    let (_scratch, mut state, now) = with_login("last");
    state.unlock_with_login(OLD, now).unwrap();
    assert!(matches!(state.remove_login_slot(now), Err(Error::LastSlot)));
    state.set_password(OWN.as_bytes(), now).unwrap();
    state.remove_login_slot(now).unwrap();
    assert!(matches!(state.remove_login_slot(now), Err(Error::Missing)));
}

#[test]
fn nothing_of_this_works_on_a_vault_that_is_locked() {
    let (_scratch, mut state, now) = with_login("locked");
    assert!(matches!(
        state.set_login_slot(NEW.as_bytes(), now),
        Err(Error::Locked)
    ));
    assert!(matches!(state.remove_login_slot(now), Err(Error::Locked)));
}

#[test]
fn a_password_that_did_not_open_is_remembered_for_ten_minutes() {
    assert_eq!(REMEMBERED_FOR, Duration::from_secs(600));
}
