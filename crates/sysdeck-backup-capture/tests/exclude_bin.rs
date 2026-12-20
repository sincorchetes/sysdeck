//! The file of exclusions as the program meets it: a file that is wrong stops a copy before it
//! begins, and what it says is never repeated.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};

use sysdeck_backup_key::Confirmation;
use sysdeck_backup_repo::{Password, RepoPath, Repository, RusticRepository};
use sysdeck_testutil::TempDir;

const BIN: &str = env!("CARGO_BIN_EXE_sysdeck-backup-capture");
const KEY: &str = "a key for the tests, not a real one";
const COPY: &[u8] = b"capture run=00000000000000ab vg=vg0 lv=home\n";

struct World {
    dir: TempDir,
}

impl World {
    /// Ready to copy in every way but one: the volume is listed and nothing is mounted for it.
    fn new() -> Self {
        let dir = TempDir::new("exclude-bin");
        let repo = dir.path().join("repo");
        let folder = RepoPath::new(repo.to_str().unwrap()).unwrap();
        let made = RusticRepository::init(&folder, &Password::new(KEY.into()).unwrap()).unwrap();
        let id = made.pin().id;
        let at = |name: &str| dir.path().join(name);
        fs::write(at("pin"), id.as_str()).unwrap();
        fs::write(
            at("recovery"),
            Confirmation {
                repository: id,
                at: 1,
            }
            .encode(),
        )
        .unwrap();
        fs::write(at("repository"), repo.to_str().unwrap()).unwrap();
        fs::write(at("key"), KEY).unwrap();
        fs::write(at("volumes"), "vg0/home /home\n").unwrap();
        Self { dir }
    }

    fn ask(&self, line: &[u8]) -> (Option<i32>, String, String) {
        let at = |name: &str| self.dir.path().join(name).display().to_string();
        let (mut client, server) = UnixStream::pair().unwrap();
        let mut child = Command::new(BIN)
            .args(["--repository", &at("repository"), "--key", &at("key")])
            .args(["--pin", &at("pin"), "--recovery", &at("recovery")])
            .args(["--volumes", &at("volumes"), "--mount-root", &at("mnt")])
            .args(["--exclude", &at("exclude")])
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

    fn exclude(&self, text: &str) {
        fs::write(self.dir.path().join("exclude"), text).unwrap();
    }
}

#[test]
fn with_no_file_or_a_good_one_the_copy_goes_on_to_what_it_always_asks() {
    let world = World::new();
    let (status, said, err) = world.ask(COPY);
    assert_eq!(
        (status, said.as_str()),
        (Some(0), "ERR refused\n"),
        "no file: {err}"
    );
    world.exclude("# what is left out\n*: *.swp\nvg0/home: /downloads\n");
    let (status, said, err) = world.ask(COPY);
    assert_eq!(
        (status, said.as_str()),
        (Some(0), "ERR refused\n"),
        "a good file: {err}"
    );
}

#[test]
fn a_file_that_is_wrong_stops_the_copy_before_anything_is_asked_and_says_only_a_word() {
    for text in [
        "nonsense\n",
        "*: *\n",
        "*: !keep\n",
        "vg0/home: /a\nvg0/home: /a\n",
    ] {
        let world = World::new();
        world.exclude(text);
        let (status, said, err) = world.ask(COPY);
        assert_eq!(
            (status, said.as_str()),
            (Some(1), "ERR failed\n"),
            "{text:?}: {err}"
        );
        assert!(err.contains("Exclude"), "{err}");
        assert!(
            !err.contains("nonsense") && !err.contains("keep"),
            "what it says is not repeated: {err}"
        );
    }
}

#[test]
fn the_question_of_the_schedule_does_not_read_the_file() {
    let world = World::new();
    world.exclude("nonsense\n");
    let (status, said, err) = world.ask(b"probe\n");
    assert_eq!(
        (status, said.as_str()),
        (Some(0), "OK reachable\n"),
        "{err}"
    );
}
