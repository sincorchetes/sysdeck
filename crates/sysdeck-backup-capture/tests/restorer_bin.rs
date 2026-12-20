//! The program that restores, as systemd starts it: what it refuses and what it says. A restore that
//! succeeds is given to somebody that is **not** the user that runs it, which a test cannot do
//! without the capability: it is the test of the virtual machine (`nix/tests/backups-restore.nix`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};

use sysdeck_backup_key::Confirmation;
use sysdeck_backup_repo::{Password, RepoPath, Repository, RusticRepository};
use sysdeck_testutil::TempDir;

const BIN: &str = env!("CARGO_BIN_EXE_sysdeck-backup-restorer");
const KEY: &str = "a key for the tests, not a real one";

struct World {
    dir: TempDir,
}

impl World {
    fn new(with_key: bool) -> Self {
        let dir = TempDir::new("restorer-bin");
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
        if with_key {
            fs::write(at("key"), KEY).unwrap();
        }
        fs::create_dir(at("restore")).unwrap();
        Self { dir }
    }

    fn ask(&self, line: &str) -> (Option<i32>, String, String) {
        let at = |name: &str| self.dir.path().join(name).display().to_string();
        let (mut client, server) = UnixStream::pair().unwrap();
        let mut child = Command::new(BIN)
            .args(["--repository", &at("repository"), "--key", &at("key")])
            .args(["--pin", &at("pin"), "--recovery", &at("recovery")])
            .args(["--restore-root", &at("restore")])
            .stdin(Stdio::from(OwnedFd::from(server.try_clone().unwrap())))
            .stdout(Stdio::from(OwnedFd::from(server)))
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        client.write_all(line.as_bytes()).unwrap();
        let mut said = String::new();
        std::io::BufRead::read_line(&mut std::io::BufReader::new(&client), &mut said).unwrap();
        drop(client);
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

fn line(uid: u32) -> String {
    format!(
        "restore run=00000000000000ab snapshot={} id={} uid={uid} gid=1000 path=/top\n",
        "a".repeat(64),
        "b".repeat(64)
    )
}

#[test]
fn what_is_not_a_request_is_refused_and_nothing_is_made() {
    let w = World::new(true);
    for bad in [
        "hello\n",
        "capture run=00000000000000ab vg=a lv=b\n",
        "restore run=zz\n",
        "probe\n",
    ] {
        let (status, said, _) = w.ask(bad);
        assert_eq!(
            (status, said.as_str()),
            (Some(0), "ERR refused\n"),
            "{bad:?}"
        );
    }
    assert!(
        fs::read_dir(w.dir.path().join("restore"))
            .unwrap()
            .next()
            .is_none()
    );
}

#[test]
fn the_user_that_runs_it_and_the_system_are_never_given_anything() {
    let w = World::new(true);
    let me = rustix::process::getuid().as_raw();
    for uid in [0, 999, me, 60_000, u32::MAX] {
        let (status, said, err) = w.ask(&line(uid));
        assert_eq!(said, "ERR refused\n", "uid {uid}: {err}");
        assert_eq!(status, Some(0), "{err}");
    }
    assert!(
        fs::read_dir(w.dir.path().join("restore"))
            .unwrap()
            .next()
            .is_none()
    );
}

#[test]
fn without_the_key_it_serves_nothing_and_says_one_word() {
    let w = World::new(false);
    let (status, said, err) = w.ask(&line(1_000_000_000 % 60_000 + 1000));
    assert_eq!((status, said.as_str()), (Some(1), "ERR failed\n"), "{err}");
    assert!(err.contains("Key"), "{err}");
}

#[test]
fn the_key_is_the_credential_of_the_unit_when_no_file_is_named() {
    let w = World::new(false);
    let credentials = w.dir.path().join("credentials");
    fs::create_dir(&credentials).unwrap();
    fs::write(credentials.join("repokey"), KEY).unwrap();
    let at = |name: &str| w.dir.path().join(name).display().to_string();
    let (mut client, server) = UnixStream::pair().unwrap();
    let mut child = Command::new(BIN)
        .args(["--repository", &at("repository"), "--pin", &at("pin")])
        .args([
            "--recovery",
            &at("recovery"),
            "--restore-root",
            &at("restore"),
        ])
        .env("CREDENTIALS_DIRECTORY", &credentials)
        .stdin(Stdio::from(OwnedFd::from(server.try_clone().unwrap())))
        .stdout(Stdio::from(OwnedFd::from(server)))
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    client.write_all(line(0).as_bytes()).unwrap();
    let mut said = String::new();
    std::io::BufRead::read_line(&mut std::io::BufReader::new(&client), &mut said).unwrap();
    drop(client);
    assert_eq!(child.wait().unwrap().code(), Some(0));
    assert_eq!(
        said, "ERR refused\n",
        "the repository opened with the key of the credential, and uid 0 is not a person"
    );
}
