#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::os::unix::fs::PermissionsExt;

use sysdeck_backup_key::{CredName, FakeSealer, Pcrs, SealError, Sealer, Sealing, Secret};
use sysdeck_testutil::TempDir;

fn name() -> CredName {
    CredName::new("repokey").unwrap()
}

#[test]
fn what_the_fake_seals_it_gives_back_and_it_says_how_it_was_asked() {
    let dir = TempDir::new("fake-sealer");
    let to = dir.path().join("repokey.cred");
    let mut sealer = FakeSealer::new(true);
    assert!(sealer.tpm2_available());
    assert!(!FakeSealer::new(false).tpm2_available());
    let how = Sealing::best(true, Pcrs::secure_boot());
    sealer
        .seal(
            &name(),
            &Secret::new(b"the key".to_vec()).unwrap(),
            &how,
            &to,
        )
        .unwrap();
    assert_eq!(sealer.sealed_with, [how]);
    assert_eq!(
        fs::metadata(&to).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(sealer.unseal(&name(), &to).unwrap().expose(), b"the key");
    assert_eq!(
        sealer.unseal(&CredName::new("other").unwrap(), &to).err(),
        Some(SealError::Failed),
        "a credential has the name it was made with"
    );
}

#[test]
fn nothing_is_overwritten_and_a_failure_is_the_one_it_was_told() {
    let dir = TempDir::new("fake-sealer-exists");
    let to = dir.path().join("repokey.cred");
    let secret = Secret::new(b"k".to_vec()).unwrap();
    let how = Sealing::best(false, Pcrs::secure_boot());
    let mut sealer = FakeSealer::new(false);
    sealer.seal(&name(), &secret, &how, &to).unwrap();
    assert_eq!(
        sealer.seal(&name(), &secret, &how, &to),
        Err(SealError::Exists)
    );
    sealer.fail = Some(SealError::TimedOut);
    assert_eq!(sealer.unseal(&name(), &to).err(), Some(SealError::TimedOut));
    assert_eq!(
        sealer.seal(&name(), &secret, &how, &dir.path().join("b")),
        Err(SealError::TimedOut)
    );
    sealer.fail = None;
    fs::write(&to, "not a credential").unwrap();
    assert_eq!(sealer.unseal(&name(), &to).err(), Some(SealError::Failed));
    fs::write(&to, "FAKE repokey 6").unwrap();
    assert_eq!(
        sealer.unseal(&name(), &to).err(),
        Some(SealError::Failed),
        "odd digits"
    );
    assert_eq!(
        sealer.unseal(&name(), &dir.path().join("none")).err(),
        Some(SealError::Failed)
    );
}
