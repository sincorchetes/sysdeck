//! What keeps a backup apart from a retention run (`docs/design/backups.md`): the repository
//! keeps no lock of its own (`tests/rustic_library.rs`), so the runs are serialized by a `flock`
//! of ours. A retention run holds the repository alone; a backup, a check and a read share it.

mod common;

use std::{fs, thread};

use common::{Real, keep_one, password, repo_path, two_snapshots};
use sysdeck_backup_repo::{
    BackupSpec, CheckScope, Planned, RepoError, Repository, Retention, RusticRepository, Skip,
    TreePath, contract::Harness,
};

fn lock_file(real: &Real) -> fs::File {
    fs::File::options()
        .create(true)
        .append(true)
        .open(real.repo_dir().join("sysdeck-lock"))
        .unwrap()
}

#[test]
fn a_backup_a_check_and_a_read_share_the_repository() {
    let mut real = Real::new();
    two_snapshots(&mut real);
    let running = lock_file(&real);
    running.lock_shared().unwrap();
    real.backup();
    assert!(real.repo.check(CheckScope::Structure).unwrap().is_clean());
    assert_eq!(real.repo.snapshots().unwrap().len(), 3);
}

#[test]
fn a_running_backup_stops_a_retention_run_and_nothing_is_deleted() {
    let mut real = Real::new();
    two_snapshots(&mut real);
    let pin = real.repo.pin();
    let Planned::Ready(plan) = real.repo.plan_retention(&keep_one(), &pin).unwrap() else {
        panic!("the guards should pass");
    };
    let running = lock_file(&real);
    running.lock_shared().unwrap();
    assert!(matches!(
        real.repo.plan_retention(&keep_one(), &pin).unwrap(),
        Planned::Ready(_)
    ));
    assert_eq!(
        real.repo.apply_retention(&plan).unwrap(),
        Retention::Skipped(Skip::Locked)
    );
    assert_eq!(real.repo.snapshots().unwrap().len(), 2);
    drop(running);
    assert!(matches!(
        real.repo.apply_retention(&plan).unwrap(),
        Retention::Applied { .. }
    ));
}

#[test]
fn a_retention_run_excludes_every_other_run_and_they_say_busy() {
    let mut real = Real::new();
    two_snapshots(&mut real);
    let pin = real.repo.pin();
    let id = real.repo.snapshots().unwrap()[0].id.clone();
    let alone = lock_file(&real);
    alone.lock().unwrap();
    let spec = BackupSpec::new(real.root());
    assert_eq!(real.repo.backup(&spec).unwrap_err(), RepoError::Busy);
    assert_eq!(
        real.repo.check(CheckScope::Structure).unwrap_err(),
        RepoError::Busy
    );
    assert_eq!(real.repo.snapshots().unwrap_err(), RepoError::Busy);
    let id = &id;
    let root = TreePath::root();
    assert_eq!(real.repo.list_dir(id, &root).unwrap_err(), RepoError::Busy);
    assert_eq!(
        real.repo.plan_retention(&keep_one(), &pin).unwrap(),
        Planned::Skipped(Skip::Locked)
    );
}

#[test]
fn the_destination_that_is_not_mounted_is_not_written_to() {
    let mut real = Real::new();
    two_snapshots(&mut real);
    let pin = real.repo.pin();
    let aside = real.dir.path().join("aside");
    fs::rename(real.repo_dir(), &aside).unwrap();
    fs::create_dir(real.repo_dir()).unwrap();
    assert_eq!(
        real.repo.plan_retention(&keep_one(), &pin).unwrap(),
        Planned::Skipped(Skip::Unreachable)
    );
    assert_eq!(
        real.repo.backup(&BackupSpec::new(real.root())).unwrap_err(),
        RepoError::NotARepository
    );
    assert_eq!(
        fs::read_dir(real.repo_dir()).unwrap().count(),
        0,
        "a lock file was made in the empty folder"
    );
}

/// Both at once, from two values on the same repository: whatever order they run in, each call
/// either does its work or says that it could not, and the repository is whole at the end.
#[test]
fn a_backup_loop_and_a_retention_loop_at_once_end_with_a_whole_repository() {
    let mut real = Real::new();
    two_snapshots(&mut real);
    let path = repo_path(real.dir.path());
    let mut backups = RusticRepository::open(&path, &password()).unwrap();
    let mut retention = RusticRepository::open(&path, &password()).unwrap();
    let (src, root) = (real.source_dir(), real.root());
    let (mut done, mut busy, mut applied, mut skipped) = (0, 0, 0, 0);
    thread::scope(|scope| {
        let writer = scope.spawn(|| {
            let (mut done, mut busy) = (0, 0);
            for round in 0..8u8 {
                fs::write(src.join("f"), vec![round; 200_000]).unwrap();
                match backups.backup(&BackupSpec::new(root.clone())) {
                    Ok(_) => done += 1,
                    Err(RepoError::Busy) => busy += 1,
                    Err(other) => panic!("a backup failed with {other:?}"),
                }
            }
            (done, busy)
        });
        for _ in 0..8 {
            let pin = retention.pin();
            match retention.plan_retention(&keep_one(), &pin).unwrap() {
                Planned::Ready(plan) => match retention.apply_retention(&plan).unwrap() {
                    Retention::Applied { .. } => applied += 1,
                    Retention::Skipped(_) => skipped += 1,
                },
                Planned::Skipped(_) => skipped += 1,
            }
        }
        (done, busy) = writer.join().unwrap();
    });
    eprintln!(
        "MEASURED backups done {done}, busy {busy}; retention applied {applied}, skipped {skipped}"
    );
    assert_eq!(done + busy, 8);
    // Once it is quiet, a retention run applies.
    let pin = retention.pin();
    let Planned::Ready(plan) = retention.plan_retention(&keep_one(), &pin).unwrap() else {
        panic!("the guards should pass when nobody else runs");
    };
    assert!(matches!(
        retention.apply_retention(&plan).unwrap(),
        Retention::Applied { .. }
    ));
    let report = real.repo.check(CheckScope::ReadData(100)).unwrap();
    assert!(report.is_clean(), "{report:?}");
    let snapshots = real.repo.snapshots().unwrap();
    assert!(!snapshots.is_empty());
    for snapshot in &snapshots {
        real.repo.list_dir(&snapshot.id, &TreePath::root()).unwrap();
    }
}
