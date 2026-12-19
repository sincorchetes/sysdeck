//! The real sealer against a `systemd-creds` that is a script, the part about its limits: a program
//! that hangs, that floods, that fails half way, that is busy to exec.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::time::{Duration, Instant};

use common::{Stub, name, secret, tpm};
use sysdeck_backup_key::{SealError, Sealer, SystemdCreds};
use sysdeck_testutil::TempDir;

#[test]
fn a_program_that_hangs_is_killed_at_the_deadline_and_leaves_nothing() {
    let stub = Stub::new();
    stub.mark("hang");
    let to = stub.dir.path().join("repokey.cred");
    let started = Instant::now();
    assert_eq!(
        stub.sealer(300).seal(&name(), &secret(), &tpm(), &to),
        Err(SealError::TimedOut)
    );
    let took = started.elapsed();
    assert!(
        took >= Duration::from_millis(300) && took < Duration::from_secs(5),
        "{took:?}"
    );
    assert!(!to.exists() && !stub.dir.path().join("repokey.cred.new").exists());
}

#[test]
fn what_comes_back_is_the_secret_and_is_bounded() {
    let stub = Stub::new();
    let to = stub.dir.path().join("repokey.cred");
    let mut sealer = stub.sealer(5000);
    sealer.seal(&name(), &secret(), &tpm(), &to).unwrap();
    let back = sealer.unseal(&name(), &to).unwrap();
    assert_eq!(back.expose(), b"the key of the repository");
    let calls = stub.calls();
    assert!(
        calls
            .iter()
            .any(|l| *l == format!("decrypt --name=repokey {} -", to.display())),
        "{calls:?}"
    );
    stub.mark("empty");
    assert_eq!(
        sealer.unseal(&name(), &to).err(),
        Some(SealError::Failed),
        "an empty credential is none"
    );
    std::fs::remove_file(stub.dir.path().join("empty")).unwrap();
    stub.mark("flood");
    assert_eq!(sealer.unseal(&name(), &to).err(), Some(SealError::TooLong));
    std::fs::remove_file(stub.dir.path().join("flood")).unwrap();
    stub.mark("fail");
    assert_eq!(sealer.unseal(&name(), &to).err(), Some(SealError::Failed));
}

#[test]
fn a_program_that_makes_the_file_and_then_fails_installs_nothing() {
    let stub = Stub::new();
    stub.mark("partial");
    let to = stub.dir.path().join("repokey.cred");
    assert_eq!(
        stub.sealer(5000).seal(&name(), &secret(), &tpm(), &to),
        Err(SealError::Failed)
    );
    assert!(
        !to.exists(),
        "a credential is installed only if the program said it was whole"
    );
    assert!(!stub.dir.path().join("repokey.cred.new").exists());
}

#[test]
fn a_program_that_says_it_is_done_without_making_the_file_installs_nothing() {
    let stub = Stub::new();
    stub.mark("nofile");
    let to = stub.dir.path().join("repokey.cred");
    assert_eq!(
        stub.sealer(5000).seal(&name(), &secret(), &tpm(), &to),
        Err(SealError::Failed)
    );
    assert!(!to.exists());
}

#[test]
fn a_credential_may_be_exactly_as_long_as_a_secret_may_and_not_a_byte_more() {
    let stub = Stub::new();
    let to = stub.dir.path().join("repokey.cred");
    fs::write(&to, "x").unwrap();
    let mut sealer = stub.sealer(10_000);
    stub.mark("exact");
    assert_eq!(sealer.unseal(&name(), &to).unwrap().len(), 4096);
    std::fs::remove_file(stub.dir.path().join("exact")).unwrap();
    stub.mark("over");
    assert_eq!(sealer.unseal(&name(), &to).err(), Some(SealError::TooLong));
}

#[test]
fn a_program_that_is_busy_to_exec_is_tried_again_and_a_missing_one_is_not() {
    let stub = Stub::new();
    stub.mark("tpm");
    // A file that is open for writing cannot be executed: that is a program being replaced.
    let writer = fs::File::options()
        .write(true)
        .open(stub.program())
        .unwrap();
    let letting = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        drop(writer);
    });
    assert!(
        stub.sealer(5000).tpm2_available(),
        "it waited for the program and ran it"
    );
    letting.join().unwrap();

    let dir = TempDir::new("creds-gone");
    let started = Instant::now();
    let mut missing =
        SystemdCreds::new(&dir.path().join("nothing"), Duration::from_secs(1)).unwrap();
    assert!(!missing.tpm2_available());
    assert!(
        started.elapsed() < Duration::from_millis(300),
        "no waiting for what is not there"
    );
}
