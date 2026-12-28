//! The real sealer against a `systemd-creds` that is a script: what it is asked, what it is given on
//! its standard input, what it may print, and what happens when it fails, hangs or floods. The real
//! program is tried in a VM (`nix/tests/`), where there is a root and a key of the host.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Duration;

use common::{Stub, name, secret, tpm};
use sysdeck_backup_key::{Pcrs, SealError, Sealer, Sealing, SystemdCreds};
use sysdeck_testutil::TempDir;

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
    // A clean environment: only the language is set, and no HOME is there. A shell that is given
    // no PATH gives itself one, and which one depends on the shell (none, `/no-such-path`, the
    // folders of the system): what matters is that it is not the one of whoever asked.
    let path = calls[1]
        .strip_prefix("env:C::")
        .unwrap_or_else(|| panic!("the language and no home: {}", calls[1]));
    let ours = std::env::var("PATH").unwrap_or_default();
    assert!(path != ours || ours.is_empty(), "{path}");
    assert!(
        !path.contains(&stub.dir.path().display().to_string()),
        "{path}"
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
fn a_tpm_that_the_firmware_does_not_declare_is_still_one_to_seal_to_and_a_missing_piece_is_not() {
    let stub = Stub::new();
    let mut sealer = stub.sealer(5000);
    stub.mark("partial-tpm");
    assert!(
        sealer.tpm2_available(),
        "the driver and the libraries are there: partial is enough to seal"
    );
    std::fs::remove_file(stub.dir.path().join("partial-tpm")).unwrap();
    stub.mark("no-libraries");
    assert!(
        !sealer.tpm2_available(),
        "a driver with no libraries cannot be used"
    );
    std::fs::remove_file(stub.dir.path().join("no-libraries")).unwrap();
    stub.mark("no-tpm");
    assert!(!sealer.tpm2_available());
    std::fs::remove_file(stub.dir.path().join("no-tpm")).unwrap();
    stub.mark("tpm");
    assert!(
        sealer.tpm2_available(),
        "exit 0 is a TPM whatever it printed"
    );
}
