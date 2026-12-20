//! The question that the schedule asks, through the program as systemd starts it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};

use sysdeck_backup_repo::{Password, RepoPath, Repository, RusticRepository};
use sysdeck_testutil::TempDir;

const BIN: &str = env!("CARGO_BIN_EXE_sysdeck-backup-capture");
const KEY: &str = "a key for the tests, not a real one";

struct World {
    dir: TempDir,
}

impl World {
    /// A repository that is pinned, and **nothing else**: no list of volumes and no recovery key.
    fn new() -> Self {
        let dir = TempDir::new("probe-bin");
        let folder = dir.path().join("repo");
        let path = RepoPath::new(folder.to_str().unwrap()).unwrap();
        let repo = RusticRepository::init(&path, &Password::new(KEY.into()).unwrap()).unwrap();
        fs::write(dir.path().join("repository"), folder.to_str().unwrap()).unwrap();
        fs::write(dir.path().join("key"), KEY).unwrap();
        fs::write(dir.path().join("pin"), repo.pin().id.as_str()).unwrap();
        Self { dir }
    }

    fn at(&self, name: &str) -> String {
        self.dir.path().join(name).display().to_string()
    }

    fn ask(&self, line: &[u8]) -> (Option<i32>, String, String) {
        let (mut client, server) = UnixStream::pair().unwrap();
        let mut child = Command::new(BIN)
            .args(["--repository", &self.at("repository")])
            .args(["--key", &self.at("key")])
            .args(["--pin", &self.at("pin")])
            .args(["--recovery", &self.at("recovery")])
            .args(["--volumes", &self.at("volumes")])
            .args(["--mount-root", &self.at("mnt")])
            .stdin(Stdio::from(OwnedFd::from(server.try_clone().unwrap())))
            .stdout(Stdio::from(OwnedFd::from(server)))
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let _ = client.write_all(line);
        let mut said = String::new();
        let _ = client.read_to_string(&mut said);
        let status = child.wait().unwrap().code();
        let mut err = String::new();
        child
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut err)
            .unwrap();
        (status, said, err)
    }
}

#[test]
fn the_pinned_repository_is_reachable_and_the_question_needs_no_list_and_no_recovery_key() {
    let world = World::new();
    let (status, said, err) = world.ask(b"probe\n");
    assert_eq!(
        (status, said.as_str()),
        (Some(0), "OK reachable\n"),
        "{err}"
    );
}

#[test]
fn a_disk_that_is_not_plugged_in_is_offline_with_or_without_its_folder() {
    let world = World::new();
    fs::remove_dir_all(world.dir.path().join("repo")).unwrap();
    let (status, said, err) = world.ask(b"probe\n");
    assert_eq!((status, said.as_str()), (Some(0), "OK offline\n"), "{err}");
    fs::create_dir(world.dir.path().join("repo")).unwrap();
    assert_eq!(
        world.ask(b"probe\n").1,
        "OK offline\n",
        "the mount point, empty"
    );
    fs::remove_file(world.dir.path().join("key")).unwrap();
    assert_eq!(
        world.ask(b"probe\n").1,
        "OK offline\n",
        "and it needs no key to say so"
    );
}

#[test]
fn something_else_where_the_repository_should_be_is_wrong_and_not_offline() {
    let world = World::new();
    fs::write(world.dir.path().join("pin"), "3".repeat(64)).unwrap();
    assert_eq!(
        world.ask(b"probe\n").1,
        "OK wrong\n",
        "another repository is pinned"
    );
    fs::write(world.dir.path().join("pin"), "x").unwrap();
    let (status, said, _) = world.ask(b"probe\n");
    assert_eq!(
        (status, said.as_str()),
        (Some(0), "ERR failed\n"),
        "a pin that is not an id: it cannot tell"
    );
}

#[test]
fn only_the_bare_word_is_the_question_and_a_copy_is_asked_as_before() {
    let world = World::new();
    assert_eq!(world.ask(b"probe now\n").1, "ERR refused\n");
    assert_eq!(world.ask(b"PROBE\n").1, "ERR refused\n");
    let (status, said, err) = world.ask(b"capture run=00000000000000ab vg=vg0 lv=home\n");
    assert_eq!(
        (status, said.as_str()),
        (Some(1), "ERR failed\n"),
        "no list of volumes: a copy is not ready: {err}"
    );
    assert!(err.contains("Volumes"), "{err}");
}
