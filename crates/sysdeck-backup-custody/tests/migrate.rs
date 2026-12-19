//! A repository that has its key in a file moves into custody, and the file goes last.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;

use common::{Answers, Script, World, random};
use sysdeck_backup_capture::check_recovery;
use sysdeck_backup_custody::{Confirmed, Error, migrate, status};
use sysdeck_backup_key::{CredName, FakeSealer, SealError, Sealer};
use sysdeck_backup_repo::{Password, RepoError, RepoPath, Repository, RusticRepository};

const PLAIN: &str = "the key that was in a file, not a real one";

fn folder(world: &World) -> RepoPath {
    RepoPath::new(world.repo_dir().to_str().unwrap()).unwrap()
}

/// A repository made as it was before the custody: a key in a file, no pin, no recovery.
fn old_system() -> World {
    let world = World::new();
    RusticRepository::init(&folder(&world), &Password::new(PLAIN.to_owned()).unwrap()).unwrap();
    fs::write(&world.layout.legacy_key, format!("{PLAIN}\n")).unwrap();
    world
}

fn open(world: &World, password: &str) -> Result<RusticRepository, RepoError> {
    RusticRepository::open(&folder(world), &Password::new(password.to_owned()).unwrap())
}

#[test]
fn the_key_in_a_file_is_sealed_checked_confirmed_and_only_then_removed() {
    let world = old_system();
    let (mut sealer, mut console) = (FakeSealer::new(true), Script::new(Answers::Right));
    let done = migrate(&world.layout, &mut sealer, &mut random(), &mut console, 9).unwrap();
    assert_eq!(done.sealing, "tpm2 pcrs=7");
    assert!(!world.layout.legacy_key.exists(), "the plain key is gone");
    let sealed = sealer
        .unseal(&CredName::new("repokey").unwrap(), &world.layout.credential)
        .unwrap();
    assert_eq!(sealed.expose(), PLAIN.as_bytes(), "the same key, sealed");
    assert!(
        open(&world, PLAIN).is_ok(),
        "which is still the key of the repository"
    );
    assert!(open(&world, &console.shown_key().unwrap()).is_ok());
    assert_eq!(check_recovery(&world.layout.paths), Ok(()));
    assert_eq!(
        fs::read_to_string(&world.layout.paths.pin).unwrap(),
        format!("{}\n", done.repository.as_str()),
        "pinned on the way, as the repository that it is"
    );
    assert!(world.repo_dir().join("sysdeck-marker").is_file());
    assert!(status(&world.layout).is_well());
}

#[test]
fn a_seal_that_fails_leaves_the_plain_key_where_it_was_and_no_credential() {
    let world = old_system();
    let mut sealer = FakeSealer::new(false);
    sealer.fail = Some(SealError::TimedOut);
    let result = migrate(
        &world.layout,
        &mut sealer,
        &mut random(),
        &mut Script::new(Answers::Right),
        1,
    );
    assert_eq!(result.err(), Some(Error::Seal(SealError::TimedOut)));
    assert_eq!(
        fs::read_to_string(&world.layout.legacy_key).unwrap(),
        format!("{PLAIN}\n")
    );
    assert!(!world.layout.credential.exists() && !world.layout.paths.recovery.exists());
    assert!(status(&world.layout).plain_key);
}

#[test]
fn a_recovery_key_that_is_not_confirmed_leaves_the_plain_key_too_and_can_be_run_again() {
    let world = old_system();
    let mut sealer = FakeSealer::new(false);
    let result = migrate(
        &world.layout,
        &mut sealer,
        &mut random(),
        &mut Script::new(Answers::Nobody),
        1,
    );
    assert_eq!(result.err(), Some(Error::NotConfirmed));
    assert!(
        world.layout.legacy_key.exists(),
        "the plain key is the last thing that goes"
    );
    assert!(world.layout.credential.exists());
    assert!(check_recovery(&world.layout.paths).is_err());
    assert_eq!(status(&world.layout).confirmed, Confirmed::No);

    migrate(
        &world.layout,
        &mut sealer,
        &mut random(),
        &mut Script::new(Answers::Right),
        2,
    )
    .unwrap();
    assert_eq!(sealer.sealed_with.len(), 1, "sealed once");
    assert!(!world.layout.legacy_key.exists());
    assert!(status(&world.layout).is_well());
}

#[test]
fn a_file_that_is_not_the_key_of_the_repository_changes_nothing() {
    let world = old_system();
    fs::write(&world.layout.legacy_key, "another key").unwrap();
    let mut sealer = FakeSealer::new(false);
    let result = migrate(
        &world.layout,
        &mut sealer,
        &mut random(),
        &mut Script::new(Answers::Right),
        1,
    );
    assert_eq!(
        result.err(),
        Some(Error::Repository(RepoError::WrongPassword))
    );
    assert!(world.layout.legacy_key.exists());
    assert!(!world.layout.credential.exists() && !world.layout.paths.pin.exists());
}

#[test]
fn a_repository_with_a_pin_of_another_one_is_not_moved_and_a_sealed_key_of_another_is_not_replaced()
{
    let world = old_system();
    fs::write(&world.layout.paths.pin, format!("{}\n", "3".repeat(64))).unwrap();
    let mut sealer = FakeSealer::new(false);
    let result = migrate(
        &world.layout,
        &mut sealer,
        &mut random(),
        &mut Script::new(Answers::Right),
        1,
    );
    assert_eq!(
        result.err(),
        Some(Error::Exists("a pin of another repository"))
    );
    assert!(world.layout.legacy_key.exists() && !world.layout.credential.exists());
    fs::remove_file(&world.layout.paths.pin).unwrap();

    let other = sysdeck_backup_key::Secret::new(b"another key sealed before".to_vec()).unwrap();
    let how = sysdeck_backup_key::Sealing::best(false, sysdeck_backup_key::Pcrs::secure_boot());
    sealer
        .seal(
            &CredName::new("repokey").unwrap(),
            &other,
            &how,
            &world.layout.credential,
        )
        .unwrap();
    let result = migrate(
        &world.layout,
        &mut sealer,
        &mut random(),
        &mut Script::new(Answers::Right),
        1,
    );
    assert_eq!(
        result.err(),
        Some(Error::Exists("a sealed credential of another key"))
    );
    assert!(world.layout.legacy_key.exists());
}

#[test]
fn a_missing_or_oversized_plain_file_and_a_missing_repository_are_told_as_that() {
    let world = old_system();
    let mut sealer = FakeSealer::new(false);
    fs::remove_file(&world.layout.legacy_key).unwrap();
    let result = migrate(
        &world.layout,
        &mut sealer,
        &mut random(),
        &mut Script::new(Answers::Right),
        1,
    );
    assert!(matches!(result, Err(Error::Unready(_))));
    fs::write(&world.layout.legacy_key, "k".repeat(5000)).unwrap();
    let result = migrate(
        &world.layout,
        &mut sealer,
        &mut random(),
        &mut Script::new(Answers::Right),
        1,
    );
    assert!(matches!(result, Err(Error::Unready(_))));
    fs::write(&world.layout.legacy_key, PLAIN).unwrap();
    fs::remove_file(world.dir.path().join("repository")).unwrap();
    let result = migrate(
        &world.layout,
        &mut sealer,
        &mut random(),
        &mut Script::new(Answers::Right),
        1,
    );
    assert!(matches!(result, Err(Error::Unready(_))));
    assert!(world.layout.legacy_key.exists());
}

#[test]
fn the_status_says_what_is_missing_and_a_confirmation_of_another_repository_is_not_one() {
    let world = old_system();
    let found = status(&world.layout);
    assert!(!found.is_well() && !found.sealed && found.pin.is_none() && found.plain_key);
    assert_eq!(found.confirmed, Confirmed::No);
    assert_eq!(found.sealing, None);
    fs::write(&world.layout.paths.pin, format!("{}\n", "a".repeat(64))).unwrap();
    let other = sysdeck_backup_key::Confirmation {
        repository: sysdeck_backup_repo::RepoId::new(&"b".repeat(64)).unwrap(),
        at: 7,
    };
    fs::write(&world.layout.paths.recovery, other.encode()).unwrap();
    assert_eq!(status(&world.layout).confirmed, Confirmed::OfAnother);
    let repo = open(&world, PLAIN).unwrap();
    let _ = repo.pin();
}

#[test]
fn a_plain_key_may_be_as_long_as_the_bound_and_not_a_byte_more() {
    let world = old_system();
    let mut sealer = FakeSealer::new(false);
    fs::write(&world.layout.legacy_key, "k".repeat(4096)).unwrap();
    let result = migrate(
        &world.layout,
        &mut sealer,
        &mut random(),
        &mut Script::new(Answers::Right),
        1,
    );
    assert!(
        matches!(result, Err(Error::Repository(RepoError::InvalidInput(_)))),
        "4096 bytes are read, and are more than a password can be: {result:?}"
    );
    fs::write(&world.layout.legacy_key, "k".repeat(4097)).unwrap();
    let result = migrate(
        &world.layout,
        &mut sealer,
        &mut random(),
        &mut Script::new(Answers::Right),
        1,
    );
    assert!(
        matches!(result, Err(Error::Unready(_))),
        "one more is not a key"
    );
    fs::write(&world.layout.legacy_key, format!("{}\n", "k".repeat(4096))).unwrap();
    let result = migrate(
        &world.layout,
        &mut sealer,
        &mut random(),
        &mut Script::new(Answers::Right),
        1,
    );
    assert!(
        matches!(result, Err(Error::Repository(RepoError::InvalidInput(_)))),
        "the end of line that an editor adds is not part of the key: {result:?}"
    );
}

#[test]
fn a_pin_that_is_there_and_is_not_an_id_is_told_as_that_and_not_written_over() {
    let world = old_system();
    fs::write(&world.layout.paths.pin, "not an id").unwrap();
    let mut sealer = FakeSealer::new(false);
    let result = migrate(
        &world.layout,
        &mut sealer,
        &mut random(),
        &mut Script::new(Answers::Right),
        1,
    );
    assert_eq!(
        result.err(),
        Some(Error::Unready(sysdeck_backup_capture::Unready::Pin))
    );
    assert_eq!(
        fs::read_to_string(&world.layout.paths.pin).unwrap(),
        "not an id"
    );
    assert!(world.layout.legacy_key.exists() && !world.layout.credential.exists());
}
