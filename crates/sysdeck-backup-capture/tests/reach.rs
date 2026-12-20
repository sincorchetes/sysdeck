#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;

use sysdeck_backup_capture::{Paths, Unready, reach};
use sysdeck_backup_repo::{Password, RepoPath, Repository, RusticRepository};
use sysdeck_backup_wire::Reach;
use sysdeck_testutil::TempDir;

const KEY: &str = "a key for the tests, not a real one";

struct World {
    dir: TempDir,
    paths: Paths,
}

impl World {
    /// The configuration names `repo`, whose key is in a file; the pin is not written yet.
    fn new() -> Self {
        let dir = TempDir::new("reach");
        let at = |name: &str| dir.path().join(name);
        fs::write(at("repository"), at("repo").to_str().unwrap()).unwrap();
        fs::write(at("key"), KEY).unwrap();
        let paths = Paths {
            repository: at("repository"),
            pin: at("pin"),
            recovery: at("recovery"),
            key: at("key"),
            volumes: at("volumes"),
            exclude: at("exclude"),
            restore_root: at("restore"),
            mount_root: at("mnt"),
        };
        Self { dir, paths }
    }

    fn make(&self, folder: &str, key: &str) -> RusticRepository {
        let path = RepoPath::new(self.dir.path().join(folder).to_str().unwrap()).unwrap();
        RusticRepository::init(&path, &Password::new(key.to_owned()).unwrap()).unwrap()
    }

    fn pin(&self, repo: &RusticRepository) {
        fs::write(&self.paths.pin, format!("{}\n", repo.pin().id.as_str())).unwrap();
    }
}

#[test]
fn a_folder_that_is_not_there_or_holds_nothing_is_a_disk_that_is_away() {
    let world = World::new();
    assert_eq!(
        reach(&world.paths),
        Ok(Reach::Offline),
        "not there: no key and no pin needed to say so"
    );
    fs::create_dir(world.dir.path().join("repo")).unwrap();
    assert_eq!(
        reach(&world.paths),
        Ok(Reach::Offline),
        "the mount point of a disk that is not plugged in"
    );
}

#[test]
fn the_pinned_repository_that_the_key_opens_is_reachable() {
    let world = World::new();
    let repo = world.make("repo", KEY);
    world.pin(&repo);
    assert_eq!(reach(&world.paths), Ok(Reach::Reachable));
}

#[test]
fn what_is_there_and_is_not_the_pinned_repository_is_wrong_and_not_a_disk_that_is_away() {
    let world = World::new();
    let theirs = world.make("repo", KEY);
    let ours = world.make("other", KEY);
    world.pin(&ours);
    assert_eq!(
        reach(&world.paths),
        Ok(Reach::Wrong),
        "another repository with the same key"
    );
    drop(theirs);
    fs::remove_dir_all(world.dir.path().join("repo")).unwrap();
    world.make("repo", "another key altogether");
    assert_eq!(
        reach(&world.paths),
        Ok(Reach::Wrong),
        "a repository that the key does not open"
    );
    fs::remove_dir_all(world.dir.path().join("repo")).unwrap();
    fs::create_dir(world.dir.path().join("repo")).unwrap();
    fs::write(world.dir.path().join("repo/holiday-photos.zip"), b"x").unwrap();
    assert_eq!(
        reach(&world.paths),
        Ok(Reach::Wrong),
        "a disk of somebody else's"
    );
}

#[test]
fn what_is_missing_from_the_configuration_is_told_as_that() {
    let world = World::new();
    fs::create_dir(world.dir.path().join("repo")).unwrap();
    fs::write(world.dir.path().join("repo/x"), b"x").unwrap();
    assert_eq!(
        reach(&world.paths),
        Err(Unready::Pin),
        "something is there and nothing is pinned"
    );
    fs::write(&world.paths.pin, format!("{}\n", "a".repeat(64))).unwrap();
    fs::remove_file(&world.paths.key).unwrap();
    assert_eq!(reach(&world.paths), Err(Unready::Key));
    fs::remove_file(&world.paths.repository).unwrap();
    assert_eq!(reach(&world.paths), Err(Unready::Repository));
}

#[test]
fn a_folder_that_is_a_file_cannot_be_looked_at_and_is_not_a_disk_that_is_away() {
    let world = World::new();
    fs::write(world.dir.path().join("repo"), b"a file").unwrap();
    assert_eq!(reach(&world.paths), Err(Unready::Open));
}
