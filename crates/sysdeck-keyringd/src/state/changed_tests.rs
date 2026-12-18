//! Two services of the same user (two sessions have two buses) over one vault file: the second
//! to save is refused, and what it changed is still there to be exported.

use sysdeck_testutil::TempDir;

use super::*;

const LIGHT: Params = Params {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};
const PASSWORD: &[u8] = b"correct horse";

fn fields(name: &str) -> Fields {
    Fields {
        name: name.into(),
        attributes: BTreeMap::new(),
        secret: Zeroizing::new("s3cret".into()),
        notes: Zeroizing::new(String::new()),
    }
}

fn names(state: &State) -> Vec<String> {
    state.list().unwrap().into_iter().map(|i| i.name).collect()
}

/// Two services that unlocked the same vault, which has one entry, `base`.
fn two(dir: &TempDir) -> (State, State, Instant) {
    let now = Instant::now();
    let mut first = State::in_folder(dir.path()).unwrap().with_params(LIGHT);
    first.create(PASSWORD, now).unwrap();
    first.add(Kind::Password, fields("base"), 1, now).unwrap();
    let mut second = State::in_folder(dir.path()).unwrap().with_params(LIGHT);
    second.unlock(PASSWORD, now).unwrap();
    (first, second, now)
}

#[test]
fn the_service_that_saves_second_is_refused_and_the_first_one_is_not_lost() {
    let dir = TempDir::new("keyringd");
    let (mut first, mut second, now) = two(&dir);
    first.add(Kind::Password, fields("mine"), 2, now).unwrap();
    let refused = second.add(Kind::Password, fields("yours"), 3, now);
    assert!(matches!(refused, Err(Error::Changed)), "{refused:?}");
    // Unlocked again from the file, the second sees the first's entry and not its own.
    second.lock();
    second.unlock(PASSWORD, now).unwrap();
    assert_eq!(names(&second), ["base", "mine"]);
}

fn unsaved_names(state: &State) -> Vec<String> {
    let items = state.list_unsaved().unwrap();
    items.into_iter().map(|item| item.name).collect()
}

#[test]
fn what_was_refused_is_kept_apart_to_be_exported_and_is_not_what_is_served() {
    let dir = TempDir::new("keyringd");
    let (mut first, mut second, now) = two(&dir);
    assert!(!second.has_unsaved());
    first.add(Kind::Password, fields("mine"), 2, now).unwrap();
    let mut yours_with_notes = fields("yours");
    yours_with_notes.notes = Zeroizing::new("kept with the rest".into());
    assert!(matches!(
        second.add(Kind::Password, yours_with_notes, 3, now),
        Err(Error::Changed)
    ));
    assert!(second.has_unsaved());
    // What is listed and read is what the file had when it was read, and not the refused entry.
    assert_eq!(names(&second), ["base"]);
    assert_eq!(unsaved_names(&second), ["base", "yours"]);
    let yours = second.list_unsaved().unwrap().remove(1).id;
    assert!(matches!(second.secret(&yours, now), Err(Error::Missing)));
    assert!(matches!(second.notes(&yours, now), Err(Error::Missing)));
    assert!(matches!(second.code(&yours, 0), Err(Error::Missing)));
    assert_eq!(
        second.secret_unsaved(&yours, now).unwrap().as_str(),
        "s3cret"
    );
    assert_eq!(
        second.notes_unsaved(&yours, now).unwrap().as_str(),
        "kept with the rest"
    );
    assert!(matches!(
        second.secret_unsaved("nope", now),
        Err(Error::Missing)
    ));
}

#[test]
fn what_is_refused_after_a_refusal_is_kept_with_it_and_the_served_vault_does_not_move() {
    let dir = TempDir::new("keyringd");
    let (mut first, mut second, now) = two(&dir);
    first.add(Kind::Password, fields("mine"), 2, now).unwrap();
    let base = second.list().unwrap()[0].id.clone();
    let mut edit = fields("renamed");
    edit.secret = Zeroizing::new("NEW".into());
    assert!(matches!(
        second.change(&base, edit, 3, now),
        Err(Error::Changed)
    ));
    assert!(matches!(
        second.add(Kind::Password, fields("more"), 4, now),
        Err(Error::Changed)
    ));
    assert_eq!(unsaved_names(&second), ["renamed", "more"]);
    assert_eq!(second.secret_unsaved(&base, now).unwrap().as_str(), "NEW");
    // The served vault is the file as it was read: the old name and the old secret.
    assert_eq!(names(&second), ["base"]);
    assert_eq!(second.secret(&base, now).unwrap().as_str(), "s3cret");
    // A refused delete does not remove it from what is served either.
    assert!(matches!(second.delete(&base, now), Err(Error::Changed)));
    assert_eq!(names(&second), ["base"]);
    assert_eq!(unsaved_names(&second), ["more"]);
}

#[test]
fn what_was_kept_apart_is_wiped_by_the_lock_and_not_there_when_opened_again() {
    let dir = TempDir::new("keyringd");
    let (mut first, mut second, now) = two(&dir);
    first.add(Kind::Password, fields("mine"), 2, now).unwrap();
    let _ = second.add(Kind::Password, fields("yours"), 3, now);
    assert!(second.has_unsaved());
    second.lock();
    assert!(!second.has_unsaved());
    assert!(matches!(second.list_unsaved(), Err(Error::Locked)));
    second.unlock(PASSWORD, now).unwrap();
    assert!(!second.has_unsaved());
    assert!(matches!(second.list_unsaved(), Err(Error::Missing)));
    assert_eq!(names(&second), ["base", "mine"]);
}

#[test]
fn a_save_that_works_leaves_nothing_apart() {
    let dir = TempDir::new("keyringd");
    let (mut first, _second, now) = two(&dir);
    first.add(Kind::Password, fields("mine"), 2, now).unwrap();
    assert!(!first.has_unsaved());
    assert!(matches!(first.list_unsaved(), Err(Error::Missing)));
}

#[test]
fn nothing_more_is_saved_after_a_refusal() {
    let dir = TempDir::new("keyringd");
    let (mut first, mut second, now) = two(&dir);
    first.add(Kind::Password, fields("mine"), 2, now).unwrap();
    assert!(matches!(
        second.add(Kind::Password, fields("yours"), 3, now),
        Err(Error::Changed)
    ));
    // Nothing more is saved either, whatever it is that is asked.
    let id = second.list().unwrap()[0].id.clone();
    assert!(matches!(second.delete(&id, now), Err(Error::Changed)));
    assert!(matches!(
        second.set_password(b"another password", now),
        Err(Error::Changed)
    ));
    assert!(matches!(
        second.set_login_slot(b"the login", now),
        Err(Error::Changed)
    ));
}

#[test]
fn a_service_that_wrote_keeps_going_and_the_other_must_unlock_again() {
    let dir = TempDir::new("keyringd");
    let (mut first, mut second, now) = two(&dir);
    first.add(Kind::Password, fields("one"), 2, now).unwrap();
    first.add(Kind::Password, fields("two"), 3, now).unwrap();
    assert_eq!(names(&first), ["base", "one", "two"]);
    assert!(matches!(
        second.change(&second.list().unwrap()[0].id.clone(), fields("x"), 4, now),
        Err(Error::Changed)
    ));
}

#[test]
fn a_file_changed_by_hand_in_place_is_a_change_too() {
    let dir = TempDir::new("keyringd");
    let (mut first, _second, now) = two(&dir);
    let file = store::path(dir.path(), VAULT).unwrap();
    let mut bytes = std::fs::read(&file).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    std::fs::write(&file, bytes).unwrap();
    let refused = first.add(Kind::Password, fields("mine"), 2, now);
    assert!(matches!(refused, Err(Error::Changed)), "{refused:?}");
}

#[test]
fn a_name_that_appears_between_the_look_and_the_making_is_said_to_be_a_vault_already() {
    let dir = TempDir::new("keyringd");
    let mut state = State::in_folder(dir.path()).unwrap().with_params(LIGHT);
    // A link that leads nowhere: `exists` says no, and the name is taken all the same, which is
    // what a vault made by another service in that instant looks like to the making.
    let file = store::path(dir.path(), VAULT).unwrap();
    std::os::unix::fs::symlink(dir.path().join("nowhere"), &file).unwrap();
    assert!(!state.exists());
    let refused = state.create(PASSWORD, Instant::now());
    assert!(matches!(refused, Err(Error::VaultExists)), "{refused:?}");
    assert!(!state.is_unlocked());
    assert!(!dir.path().join("nowhere").exists());
}

#[test]
fn a_vault_that_another_service_made_first_is_not_replaced_by_a_create() {
    let dir = TempDir::new("keyringd");
    let now = Instant::now();
    let mut first = State::in_folder(dir.path()).unwrap().with_params(LIGHT);
    let mut late = State::in_folder(dir.path()).unwrap().with_params(LIGHT);
    first.create(PASSWORD, now).unwrap();
    assert!(matches!(
        late.create(b"other", now),
        Err(Error::VaultExists)
    ));
    late.unlock(PASSWORD, now).unwrap();
}
