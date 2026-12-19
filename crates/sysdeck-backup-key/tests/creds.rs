//! The real sealer against a `systemd-creds` that is a script: what it is asked, what it is given on
//! its standard input, what it may print, and what happens when it fails, hangs or floods. The real
//! program is tried in a VM (`nix/tests/`), where there is a root and a key of the host.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sysdeck_backup_key::{CredName, Mode, Pcrs, SealError, Sealer, Sealing, Secret, SystemdCreds};
use sysdeck_testutil::TempDir;

/// A script with no program but the shell's own (a clean environment has no `PATH`): it writes down
/// what it was called with, copies its input into the file it was told to make, and does what a
/// marker file next to it says when it says anything.
const STUB: &str = r#"#!/bin/sh
d=${0%/*}
echo "$@" >> "$d/calls"
echo "env:$LC_ALL:$HOME:$PATH" >> "$d/calls"
[ -e "$d/fail" ] && exit 1
if [ -e "$d/hang" ]; then while :; do :; done; fi
if [ -e "$d/exact" ]; then i=0; while [ $i -lt 4096 ]; do printf a; i=$((i+1)); done; exit 0; fi
if [ -e "$d/over" ]; then i=0; while [ $i -lt 4097 ]; do printf a; i=$((i+1)); done; exit 0; fi
if [ -e "$d/flood" ]; then i=0; while [ $i -lt 600 ]; do printf 'aaaaaaaaaa'; i=$((i+1)); done; exit 0; fi
case "$1" in
  has-tpm2) [ -e "$d/tpm" ]; exit $? ;;
  encrypt)
    for last; do :; done
    [ -e "$d/nofile" ] && exit 0
    IFS= read -r line
    printf '%s' "$line" > "$last"
    [ -e "$d/partial" ] && exit 1
    exit 0 ;;
  decrypt)
    [ -e "$d/empty" ] && exit 0
    IFS= read -r line < "$3"
    printf '%s' "$line"
    exit 0 ;;
esac
exit 2
"#;

struct Stub {
    dir: TempDir,
}

impl Stub {
    fn new() -> Self {
        let dir = TempDir::new("creds-stub");
        let program = dir.path().join("systemd-creds");
        fs::write(&program, STUB).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        Self { dir }
    }

    fn program(&self) -> PathBuf {
        self.dir.path().join("systemd-creds")
    }

    fn mark(&self, name: &str) {
        fs::write(self.dir.path().join(name), "").unwrap();
    }

    fn calls(&self) -> Vec<String> {
        fs::read_to_string(self.dir.path().join("calls"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn sealer(&self, deadline_ms: u64) -> SystemdCreds {
        SystemdCreds::new(&self.program(), Duration::from_millis(deadline_ms)).unwrap()
    }
}

fn name() -> CredName {
    CredName::new("repokey").unwrap()
}

fn secret() -> Secret {
    Secret::new(b"the key of the repository".to_vec()).unwrap()
}

fn tpm() -> Sealing {
    Sealing::new(Mode::Tpm2, Pcrs::secure_boot())
}

#[test]
fn the_program_is_given_by_its_absolute_path_and_a_missing_one_is_unavailable() {
    assert_eq!(
        SystemdCreds::new(Path::new("systemd-creds"), Duration::from_secs(1)).err(),
        Some(SealError::Unavailable)
    );
    let dir = TempDir::new("creds-missing");
    let mut sealer =
        SystemdCreds::new(&dir.path().join("nothing"), Duration::from_secs(1)).unwrap();
    assert!(!sealer.tpm2_available());
    let to = dir.path().join("out");
    assert_eq!(
        sealer.seal(&name(), &secret(), &tpm(), &to),
        Err(SealError::Unavailable)
    );
    assert!(!to.exists());
}

#[test]
fn a_tpm_is_there_when_the_program_says_so() {
    let stub = Stub::new();
    let mut sealer = stub.sealer(5000);
    assert!(!sealer.tpm2_available());
    stub.mark("tpm");
    assert!(sealer.tpm2_available());
    assert_eq!(stub.calls()[0], "has-tpm2");
}

#[test]
fn the_secret_goes_in_on_the_standard_input_and_never_on_the_command_line() {
    let stub = Stub::new();
    let to = stub.dir.path().join("repokey.cred");
    stub.sealer(5000)
        .seal(&name(), &secret(), &tpm(), &to)
        .unwrap();
    let staged = format!("{}.new", to.display());
    let calls = stub.calls();
    assert_eq!(
        calls[0],
        format!("encrypt --name=repokey --with-key=tpm2 --tpm2-pcrs=7 - {staged}")
    );
    assert!(
        calls
            .iter()
            .all(|l| !l.contains("the key of the repository"))
    );
    // A clean environment: only the language is set. The shell of the script gives itself a PATH
    // that has no program in it when it has none, and no HOME is there.
    assert!(
        calls[1] == "env:C::" || calls[1] == "env:C::/no-such-path",
        "{}",
        calls[1]
    );
    assert_eq!(
        fs::read_to_string(&to).unwrap(),
        "the key of the repository"
    );
    assert_eq!(
        fs::metadata(&to).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(!Path::new(&staged).exists(), "nothing is left beside it");
}

#[test]
fn the_host_key_has_no_registers_in_the_call() {
    let stub = Stub::new();
    let to = stub.dir.path().join("repokey.cred");
    let host = Sealing::best(false, Pcrs::secure_boot());
    stub.sealer(5000)
        .seal(&name(), &secret(), &host, &to)
        .unwrap();
    assert!(
        stub.calls()[0].starts_with("encrypt --name=repokey --with-key=host - "),
        "{:?}",
        stub.calls()
    );
}

#[test]
fn nothing_that_is_there_is_overwritten_and_the_program_is_not_even_run() {
    let stub = Stub::new();
    let to = stub.dir.path().join("repokey.cred");
    fs::write(&to, "mine").unwrap();
    assert_eq!(
        stub.sealer(5000).seal(&name(), &secret(), &tpm(), &to),
        Err(SealError::Exists)
    );
    assert_eq!(fs::read_to_string(&to).unwrap(), "mine");
    let other = stub.dir.path().join("other.cred");
    std::os::unix::fs::symlink("/etc/passwd", &other).unwrap();
    assert_eq!(
        stub.sealer(5000).seal(&name(), &secret(), &tpm(), &other),
        Err(SealError::Exists)
    );
    let leftover = stub.dir.path().join("third.cred");
    fs::write(format!("{}.new", leftover.display()), "half").unwrap();
    assert_eq!(
        stub.sealer(5000)
            .seal(&name(), &secret(), &tpm(), &leftover),
        Err(SealError::Exists)
    );
    assert!(stub.calls().is_empty(), "{:?}", stub.calls());
}

#[test]
fn a_program_that_fails_leaves_no_credential_and_no_staging_file() {
    let stub = Stub::new();
    stub.mark("fail");
    let to = stub.dir.path().join("repokey.cred");
    assert_eq!(
        stub.sealer(5000).seal(&name(), &secret(), &tpm(), &to),
        Err(SealError::Failed)
    );
    assert!(!to.exists() && !stub.dir.path().join("repokey.cred.new").exists());
}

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
