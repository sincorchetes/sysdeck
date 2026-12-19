#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;

use common::{Answers, Script, World, random};
use sysdeck_backup_capture::check_recovery;
use sysdeck_backup_custody::{Confirmed, Error, setup, status};
use sysdeck_backup_key::{CredName, FakeSealer, SealError, Sealer};
use sysdeck_backup_repo::{Password, RepoPath, RusticRepository};

fn open(world: &World, password: &str) -> Result<RusticRepository, sysdeck_backup_repo::RepoError> {
    let folder = RepoPath::new(world.repo_dir().to_str().unwrap()).unwrap();
    RusticRepository::open(&folder, &Password::new(password.to_owned()).unwrap())
}

fn the_key(world: &World, sealer: &mut FakeSealer) -> String {
    let key = sealer
        .unseal(&CredName::new("repokey").unwrap(), &world.layout.credential)
        .unwrap();
    String::from_utf8(key.expose().to_vec()).unwrap()
}

#[test]
fn a_new_system_gets_a_sealed_key_a_repository_a_pin_and_a_confirmed_recovery_key() {
    let world = World::new();
    let (mut sealer, mut console) = (FakeSealer::new(false), Script::new(Answers::Right));
    let done = setup(
        &world.layout,
        &mut sealer,
        &mut random(),
        &mut console,
        1_800_000_000,
    )
    .unwrap();
    assert_eq!(done.sealing, "host");
    assert_eq!(fs::read_to_string(&world.layout.sealing).unwrap(), "host\n");
    assert_eq!(
        fs::read_to_string(&world.layout.paths.pin).unwrap(),
        format!("{}\n", done.repository.as_str())
    );
    assert_eq!(check_recovery(&world.layout.paths), Ok(()));
    let key = the_key(&world, &mut sealer);
    assert_eq!(key.len(), 64);
    assert!(
        open(&world, &key).is_ok(),
        "the sealed key opens the repository"
    );
    let recovery = console.shown_key().expect("the recovery key was shown");
    assert!(
        open(&world, &recovery).is_ok(),
        "and so does the recovery key, as it was shown"
    );
    assert!(!world.layout.legacy_key.exists(), "no key was ever a file");
    let everything = console.said.join("\n");
    assert!(
        !everything.contains(&key),
        "the key of the system is never shown"
    );
    assert_eq!(
        everything.matches(&recovery).count(),
        1,
        "the recovery key is shown once"
    );
    let found = status(&world.layout);
    assert!(found.is_well(), "{found:?}");
    assert_eq!(found.confirmed, Confirmed::Yes(1_800_000_000));
    assert_eq!(found.sealing.as_deref(), Some("host"));
}

#[test]
fn with_a_tpm_the_key_is_sealed_to_it_and_to_register_7() {
    let world = World::new();
    let mut sealer = FakeSealer::new(true);
    let done = setup(
        &world.layout,
        &mut sealer,
        &mut random(),
        &mut Script::new(Answers::Right),
        1,
    )
    .unwrap();
    assert_eq!(done.sealing, "tpm2 pcrs=7");
    assert_eq!(sealer.sealed_with.len(), 1);
}

#[test]
fn a_system_that_is_confirmed_is_not_set_up_again_and_nothing_changes() {
    let world = World::new();
    let mut sealer = FakeSealer::new(false);
    setup(
        &world.layout,
        &mut sealer,
        &mut random(),
        &mut Script::new(Answers::Right),
        1,
    )
    .unwrap();
    let before = (
        fs::read(&world.layout.credential).unwrap(),
        fs::read(&world.layout.paths.recovery).unwrap(),
        fs::read(&world.layout.paths.pin).unwrap(),
    );
    let again = setup(
        &world.layout,
        &mut sealer,
        &mut random(),
        &mut Script::new(Answers::Right),
        2,
    );
    assert_eq!(
        again.err(),
        Some(Error::Exists("the record of the recovery key"))
    );
    let after = (
        fs::read(&world.layout.credential).unwrap(),
        fs::read(&world.layout.paths.recovery).unwrap(),
        fs::read(&world.layout.paths.pin).unwrap(),
    );
    assert_eq!(before, after);
}

#[test]
fn a_seal_that_fails_leaves_no_repository_no_pin_and_no_credential() {
    let world = World::new();
    let mut sealer = FakeSealer::new(false);
    sealer.fail = Some(SealError::Failed);
    let result = setup(
        &world.layout,
        &mut sealer,
        &mut random(),
        &mut Script::new(Answers::Right),
        1,
    );
    assert_eq!(result.err(), Some(Error::Seal(SealError::Failed)));
    assert!(!world.repo_dir().exists() && !world.layout.paths.pin.exists());
    assert!(!world.layout.credential.exists() && !world.layout.sealing.exists());
}

#[test]
fn a_setup_that_is_not_confirmed_can_be_run_again_and_keeps_the_same_key_and_repository() {
    let world = World::new();
    let mut sealer = FakeSealer::new(false);
    let mut nobody = Script::new(Answers::Nobody);
    let first = setup(&world.layout, &mut sealer, &mut random(), &mut nobody, 1);
    assert_eq!(first.err(), Some(Error::NotConfirmed));
    assert!(world.layout.credential.exists() && world.layout.paths.pin.exists());
    assert!(
        !world.layout.paths.recovery.exists(),
        "nothing says it was confirmed"
    );
    assert!(
        check_recovery(&world.layout.paths).is_err(),
        "so no program starts"
    );
    let key = the_key(&world, &mut sealer);
    let forgotten = nobody.shown_key().unwrap();

    let mut console = Script::new(Answers::Right);
    let done = setup(&world.layout, &mut sealer, &mut random(), &mut console, 2).unwrap();
    assert_eq!(sealer.sealed_with.len(), 1, "the key was not sealed twice");
    assert_eq!(the_key(&world, &mut sealer), key, "and it is the same");
    assert_eq!(
        fs::read_to_string(&world.layout.paths.pin).unwrap(),
        format!("{}\n", done.repository.as_str())
    );
    assert!(open(&world, &key).is_ok());
    assert!(open(&world, &console.shown_key().unwrap()).is_ok());
    assert!(
        open(&world, &forgotten).is_ok(),
        "the key of the first try is a second key that nobody has, and it opens nothing for anybody"
    );
    assert!(status(&world.layout).is_well());
}

#[test]
fn three_wrong_tries_end_it_and_a_wrong_one_followed_by_a_right_one_does_not() {
    let world = World::new();
    let mut sealer = FakeSealer::new(false);
    let mut wrong = Script::new(Answers::AlwaysWrong);
    let result = setup(&world.layout, &mut sealer, &mut random(), &mut wrong, 1);
    assert_eq!(result.err(), Some(Error::NotConfirmed));
    assert_eq!(wrong.asked, 6, "two groups, three times");
    assert!(!world.layout.paths.recovery.exists());
    let mut once = Script::new(Answers::WrongThenRight);
    setup(&world.layout, &mut sealer, &mut random(), &mut once, 2).unwrap();
    assert_eq!(once.asked, 4);
    assert!(world.layout.paths.recovery.exists());
}

#[test]
fn a_key_that_was_sealed_before_the_repository_is_the_key_of_the_repository() {
    let world = World::new();
    let mut sealer = FakeSealer::new(false);
    let name = CredName::new("repokey").unwrap();
    let key =
        sysdeck_backup_key::Secret::new(b"a key that was sealed and then the power went".to_vec())
            .unwrap();
    let how = sysdeck_backup_key::Sealing::best(false, sysdeck_backup_key::Pcrs::secure_boot());
    sealer
        .seal(&name, &key, &how, &world.layout.credential)
        .unwrap();
    setup(
        &world.layout,
        &mut sealer,
        &mut random(),
        &mut Script::new(Answers::Right),
        1,
    )
    .unwrap();
    assert!(open(&world, "a key that was sealed and then the power went").is_ok());
}

#[test]
fn a_repository_that_the_key_does_not_open_stops_it_and_a_pin_of_another_is_not_replaced() {
    let world = World::new();
    let mut sealer = FakeSealer::new(false);
    setup(
        &world.layout,
        &mut sealer,
        &mut random(),
        &mut Script::new(Answers::Nobody),
        1,
    )
    .unwrap_err();
    fs::write(&world.layout.paths.pin, format!("{}\n", "3".repeat(64))).unwrap();
    let result = setup(
        &world.layout,
        &mut sealer,
        &mut random(),
        &mut Script::new(Answers::Right),
        2,
    );
    assert_eq!(
        result.err(),
        Some(Error::Exists("a pin of another repository"))
    );
    assert!(!world.layout.paths.recovery.exists());
}

/// A group of this user other than its own, to see an owner change without being root.
fn another_group(own: u32) -> Option<u32> {
    let out = std::process::Command::new("id").arg("-G").output().ok()?;
    String::from_utf8(out.stdout)
        .ok()?
        .split_whitespace()
        .filter_map(|g| g.parse::<u32>().ok())
        .find(|g| *g != own)
}

fn files_of(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        found.push(path.clone());
        if path.is_dir() {
            files_of(&path, found);
        }
    }
}

#[test]
fn everything_in_the_repository_is_the_users_when_it_is_done_the_recovery_key_and_the_lock_too() {
    use std::os::unix::fs::MetadataExt;
    let mut world = World::new();
    let me = fs::metadata(world.dir.path()).unwrap();
    let Some(gid) = another_group(me.gid()) else {
        return;
    };
    world.layout.owner = Some(sysdeck_backup_capture::Owner { uid: me.uid(), gid });
    let mut sealer = FakeSealer::new(false);
    setup(
        &world.layout,
        &mut sealer,
        &mut random(),
        &mut Script::new(Answers::Right),
        1,
    )
    .unwrap();
    let mut found = vec![world.repo_dir()];
    files_of(&world.repo_dir(), &mut found);
    assert!(found.len() > 8, "{found:?}");
    for path in &found {
        let meta = fs::symlink_metadata(path).unwrap();
        assert_eq!(
            meta.gid(),
            gid,
            "{path:?}: what the tool wrote after the first hand-over too"
        );
    }
    let keys = found
        .iter()
        .filter(|p| p.starts_with(world.repo_dir().join("keys")) && p.is_file())
        .count();
    assert_eq!(keys, 2, "the key of the system and the recovery key");
    assert!(
        world.repo_dir().join("sysdeck-lock").exists(),
        "the lock that opening it made"
    );
}
