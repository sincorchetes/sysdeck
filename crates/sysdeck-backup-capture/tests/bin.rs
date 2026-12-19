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

fn serve(request: &[u8], volumes: &str, with_key: bool) -> (Option<i32>, String, String) {
    serve_pinned(request, volumes, with_key, None)
}

/// `pin` is what the file of the pin holds; `None` is the id of the repository, `Some("")` no file.
fn serve_pinned(
    request: &[u8],
    volumes: &str,
    with_key: bool,
    pin: Option<&str>,
) -> (Option<i32>, String, String) {
    let dir = TempDir::new("capture-bin");
    let repo = dir.path().join("repo");
    let folder = RepoPath::new(repo.to_str().unwrap()).unwrap();
    RusticRepository::init(&folder, &Password::new(KEY.into()).unwrap()).unwrap();
    let at = |name: &str| dir.path().join(name);
    let pinned = RusticRepository::open(&folder, &Password::new(KEY.into()).unwrap())
        .unwrap()
        .pin()
        .id;
    match pin {
        None => fs::write(at("pin"), pinned.as_str()).unwrap(),
        Some("") => {}
        Some(other) => fs::write(at("pin"), other).unwrap(),
    }
    fs::write(at("repository"), repo.to_str().unwrap()).unwrap();
    if with_key {
        fs::write(at("key"), KEY).unwrap();
    }
    fs::write(at("volumes"), volumes).unwrap();
    let (mut client, server) = UnixStream::pair().unwrap();
    let mut child = Command::new(BIN)
        .args(["--repository", at("repository").to_str().unwrap()])
        .args(["--key", at("key").to_str().unwrap()])
        .args(["--pin", at("pin").to_str().unwrap()])
        .args(["--volumes", at("volumes").to_str().unwrap()])
        .args(["--mount-root", at("mnt").to_str().unwrap()])
        .stdin(Stdio::from(OwnedFd::from(server.try_clone().unwrap())))
        .stdout(Stdio::from(OwnedFd::from(server)))
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = client.write_all(request);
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

#[test]
fn a_volume_that_is_not_on_the_list_is_refused_and_the_class_ends_well() {
    let (status, said, err) = serve(
        b"capture run=00000000000000ab vg=vg0 lv=other\n",
        "vg0/home /home\n",
        true,
    );
    assert_eq!((status, said.as_str()), (Some(0), "ERR refused\n"), "{err}");
}

#[test]
fn a_volume_that_is_listed_but_not_mounted_is_refused_too() {
    let (status, said, err) = serve(
        b"capture run=00000000000000ab vg=vg0 lv=home\n",
        "vg0/home /home\n",
        true,
    );
    assert_eq!((status, said.as_str()), (Some(0), "ERR refused\n"), "{err}");
}

#[test]
fn what_is_not_a_request_is_refused() {
    let (status, said, _) = serve(b"hello\n", "vg0/home /home\n", true);
    assert_eq!((status, said.as_str()), (Some(0), "ERR refused\n"));
}

#[test]
fn without_the_key_or_the_list_the_class_serves_nothing_and_says_so() {
    let (status, said, err) = serve(b"capture run=00000000000000ab vg=vg0 lv=home\n", "x", true);
    assert_eq!((status, said.as_str()), (Some(1), ""), "{err}");
    assert!(err.contains("list of volumes"), "{err}");
    let (status, said, err) = serve(
        b"capture run=00000000000000ab vg=vg0 lv=home\n",
        "vg0/home /home\n",
        false,
    );
    assert_eq!((status, said.as_str()), (Some(1), ""), "{err}");
    assert!(err.contains("Key"), "{err}");
}

#[test]
fn a_repository_other_than_the_pinned_one_is_refused_before_anything_else() {
    let request = b"capture run=00000000000000ab vg=vg0 lv=home\n";
    let other = "2".repeat(64);
    let (status, said, err) = serve_pinned(request, "vg0/home /home\n", true, Some(&other));
    assert_eq!((status, said.as_str()), (Some(0), "ERR refused\n"), "{err}");
}

#[test]
fn without_a_pin_or_with_one_that_is_not_an_id_the_class_serves_nothing() {
    let request = b"capture run=00000000000000ab vg=vg0 lv=home\n";
    for pin in ["", "not an id", "ABCDEF"] {
        let (status, said, err) = serve_pinned(request, "vg0/home /home\n", true, Some(pin));
        assert_eq!((status, said.as_str()), (Some(1), ""), "{pin:?}");
        assert!(err.contains("Pin"), "{err}");
    }
}
