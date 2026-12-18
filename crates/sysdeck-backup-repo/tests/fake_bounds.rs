//! The fake's own promises: offline, spacing of snapshots, the bound of the listing, counts.

use sysdeck_backup_repo::{
    BackupSpec, FakeRepository, KeepPolicy, Password, Planned, RepoError, Repository, Skip,
    SourceRoot, limits::MAX_SNAPSHOTS,
};

fn fake() -> (FakeRepository, BackupSpec) {
    let mut repo = FakeRepository::init(&Password::new("pw".into()).unwrap());
    let root = SourceRoot::new("/work/data").unwrap();
    repo.seed(&root, &[("f", b"x")]);
    (repo, BackupSpec::new(root))
}

fn keep(last: u32) -> KeepPolicy {
    KeepPolicy::new(last, 0, 0, 0, 0).unwrap()
}

#[test]
fn an_offline_destination_is_unreachable() {
    let (mut repo, _) = fake();
    let pin = repo.pin();
    repo.go_offline();
    let planned = repo.plan_retention(&keep(1), &pin).unwrap();
    assert_eq!(planned, Planned::Skipped(Skip::Unreachable));
}

#[test]
fn snapshots_are_a_minute_apart_and_the_listing_is_bounded() {
    let (mut repo, spec) = fake();
    let first = repo.backup(&spec).unwrap();
    let second = repo.backup(&spec).unwrap();
    assert_eq!(second.time - first.time, 60);
    assert_ne!(first.id, second.id);
    for _ in 2..MAX_SNAPSHOTS {
        repo.backup(&spec).unwrap();
    }
    assert_eq!(repo.snapshots().unwrap().len(), MAX_SNAPSHOTS);
    repo.backup(&spec).unwrap();
    assert_eq!(repo.snapshots().unwrap_err(), RepoError::TooMany);
}

#[test]
fn an_empty_repository_plans_nothing_and_a_plan_counts_what_stays() {
    let (mut repo, spec) = fake();
    let pin = repo.pin();
    let Planned::Ready(empty) = repo.plan_retention(&keep(3), &pin).unwrap() else {
        panic!("an empty repository is not skipped");
    };
    assert_eq!((empty.forget().len(), empty.keep()), (0, 0));
    for _ in 0..4 {
        repo.backup(&spec).unwrap();
    }
    let Planned::Ready(plan) = repo.plan_retention(&keep(3), &pin).unwrap() else {
        panic!("guards pass");
    };
    assert_eq!((plan.forget().len(), plan.keep()), (1, 3));
}
