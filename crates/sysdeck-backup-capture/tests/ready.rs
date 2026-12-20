#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;

use sysdeck_backup_capture::{Paths, Unready, check_recovery};
use sysdeck_backup_key::Confirmation;
use sysdeck_backup_repo::RepoId;
use sysdeck_testutil::TempDir;

fn id(digit: &str) -> RepoId {
    RepoId::new(&digit.repeat(64)).unwrap()
}

fn paths(dir: &TempDir) -> Paths {
    let at = |name: &str| dir.path().join(name);
    fs::write(at("pin"), format!("{}\n", id("a").as_str())).unwrap();
    Paths {
        repository: at("repository"),
        pin: at("pin"),
        recovery: at("recovery"),
        key: at("key"),
        volumes: at("volumes"),
        exclude: at("exclude"),
        restore_root: at("restore"),
        mount_root: at("mnt"),
    }
}

fn record(paths: &Paths, of: &RepoId) {
    fs::write(
        &paths.recovery,
        Confirmation {
            repository: of.clone(),
            at: 5,
        }
        .encode(),
    )
    .unwrap();
}

#[test]
fn the_recovery_key_must_be_confirmed_for_the_repository_that_is_pinned() {
    let dir = TempDir::new("ready");
    let paths = paths(&dir);
    assert_eq!(check_recovery(&paths), Err(Unready::Recovery), "no record");
    record(&paths, &id("b"));
    assert_eq!(
        check_recovery(&paths),
        Err(Unready::Recovery),
        "the record of another repository"
    );
    record(&paths, &id("a"));
    assert_eq!(check_recovery(&paths), Ok(()));
}

#[test]
fn a_record_that_is_not_exactly_one_is_none_and_a_missing_pin_is_told_as_that() {
    let dir = TempDir::new("ready-bad");
    let paths = paths(&dir);
    let good = Confirmation {
        repository: id("a"),
        at: 5,
    }
    .encode();
    for bad in [
        String::new(),
        "recovery-key-confirmed".to_owned(),
        good.trim_end().to_owned(),
        format!("{good}{good}"),
        good.replace("repository=", "repo="),
        "x".repeat(600),
    ] {
        fs::write(&paths.recovery, &bad).unwrap();
        assert_eq!(check_recovery(&paths), Err(Unready::Recovery), "{bad:?}");
    }
    fs::write(&paths.recovery, &good).unwrap();
    fs::remove_file(&paths.pin).unwrap();
    assert_eq!(
        check_recovery(&paths),
        Err(Unready::Pin),
        "without a pin there is nothing to confirm"
    );
    fs::create_dir(paths.recovery.with_file_name("dir")).unwrap();
    let mut folder = paths.clone();
    folder.recovery = paths.recovery.with_file_name("dir");
    fs::write(&paths.pin, format!("{}\n", id("a").as_str())).unwrap();
    assert_eq!(check_recovery(&folder), Err(Unready::Recovery));
}
