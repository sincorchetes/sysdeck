//! A backup that loses a file is not a backup: the library skips what it cannot read and says
//! so only in its log, and the repository turns that into an error and forgets the snapshot.
//! The two sides run on the same folder: a file the user cannot read, and the same file read.

mod common;

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

use common::Real;
use sysdeck_backup_repo::{
    BackupSpec, Forgotten, RepoError, Repository, Skip, SourceRoot, contract::Harness,
};

/// A folder with one file the user cannot read. `None` when the run is root, which reads it.
fn with_unreadable_file(real: &mut Real) -> Option<PathBuf> {
    real.put(&[("a.txt", b"readable"), ("secret.txt", b"not for this user")]);
    let secret = real.source_dir().join("secret.txt");
    fs::set_permissions(&secret, fs::Permissions::from_mode(0o000)).unwrap();
    fs::File::open(&secret).is_err().then_some(secret)
}

fn restore(file: &Path) {
    fs::set_permissions(file, fs::Permissions::from_mode(0o600)).unwrap();
}

#[test]
fn a_user_without_permission_loses_the_file_and_the_snapshot_is_forgotten() {
    let mut real = Real::new();
    let Some(secret) = with_unreadable_file(&mut real) else {
        return;
    };
    let spec = BackupSpec::new(real.root());
    let result = real.repo.backup(&spec);
    assert_eq!(result, Err(RepoError::Incomplete { forgotten: true }));
    assert!(real.repo.snapshots().unwrap().is_empty());
    assert_eq!(real.repo.unforgotten_snapshot(), None);

    restore(&secret);
    let kept = real.repo.backup(&spec).unwrap();
    assert_eq!(real.repo.snapshots().unwrap(), [kept]);
    assert_eq!(real.repo.unforgotten_snapshot(), None);
}

#[test]
fn when_the_snapshot_cannot_be_forgotten_the_run_still_fails_and_its_id_is_noted() {
    let mut real = Real::new();
    let Some(_secret) = with_unreadable_file(&mut real) else {
        return;
    };
    fs::remove_file(real.repo_dir().join("sysdeck-marker")).unwrap();
    let result = real.repo.backup(&BackupSpec::new(real.root()));
    assert_eq!(result, Err(RepoError::Incomplete { forgotten: false }));
    let left = real.repo.snapshots().unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(real.repo.unforgotten_snapshot(), Some(&left[0].id));
}

#[test]
fn a_folder_the_user_cannot_enter_is_denied_not_missing() {
    let mut real = Real::new();
    real.put(&[("inner/f.txt", b"x")]);
    let outer = real.source_dir();
    fs::set_permissions(&outer, fs::Permissions::from_mode(0o000)).unwrap();
    let root = SourceRoot::new(outer.join("inner").to_str().unwrap()).unwrap();
    let denied = fs::metadata(outer.join("inner")).is_err();
    let result = real.repo.backup(&BackupSpec::new(root));
    fs::set_permissions(&outer, fs::Permissions::from_mode(0o700)).unwrap();
    if denied {
        assert_eq!(result, Err(RepoError::Denied));
    }
}

#[test]
fn forget_waits_for_nobody_and_deletes_nothing_when_busy() {
    let mut real = Real::new();
    real.put(&[("a.txt", b"a")]);
    let id = real.backup().id;
    let pin = real.repo.pin();
    let held = fs::File::options()
        .create(true)
        .append(true)
        .open(real.repo_dir().join("sysdeck-lock"))
        .unwrap();
    held.lock_shared().unwrap();
    assert_eq!(real.repo.forget(&id, &pin), Err(RepoError::Busy));
    drop(held);
    assert_eq!(real.repo.snapshots().unwrap().len(), 1);
    assert_eq!(real.repo.forget(&id, &pin), Ok(Forgotten::Done));
}

#[test]
fn a_lock_of_another_tool_stops_a_forget() {
    let mut real = Real::new();
    real.put(&[("a.txt", b"a")]);
    let id = real.backup().id;
    let pin = real.repo.pin();
    fs::create_dir_all(real.repo_dir().join("locks")).unwrap();
    fs::write(real.repo_dir().join("locks").join("abc"), b"{}").unwrap();
    assert_eq!(
        real.repo.forget(&id, &pin),
        Ok(Forgotten::Skipped(Skip::Locked))
    );
    assert_eq!(real.repo.snapshots().unwrap().len(), 1);
}

#[test]
fn a_repository_swapped_after_it_was_opened_is_not_written_to() {
    let mut real = Real::new();
    real.put(&[("a.txt", b"a")]);
    let other = Real::new();
    let (mine, theirs) = (real.repo_dir(), other.repo_dir());
    fs::rename(&mine, real.dir.path().join("moved")).unwrap();
    fs::rename(&theirs, &mine).unwrap();
    let result = real.repo.backup(&BackupSpec::new(real.root()));
    assert_eq!(result, Err(RepoError::NotARepository));
    let written = fs::read_dir(mine.join("snapshots")).unwrap().count();
    assert_eq!(
        written, 0,
        "nothing was written to the repository that stands there"
    );
}
