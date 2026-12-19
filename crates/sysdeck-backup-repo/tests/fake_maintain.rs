//! The fake's maintenance, which the services' tests rely on: the list of incomplete snapshots, and
//! a prune that takes what a test said was unused.

use sysdeck_backup_repo::{
    BackupSpec, FakeRepository, Password, Pruned, RepoId, RepoPin, Repository, Settled, Skip,
    SnapshotId, SourceRoot,
};

fn with_a_snapshot() -> (FakeRepository, SnapshotId) {
    let mut repo = FakeRepository::init(&Password::new("a test password".into()).unwrap());
    let root = SourceRoot::new("/data").unwrap();
    repo.seed(&root, &[("a", b"a")]);
    let id = repo.backup(&BackupSpec::new(root)).unwrap().id;
    (repo, id)
}

fn absent() -> SnapshotId {
    SnapshotId::new(&"7".repeat(64)).unwrap()
}

#[test]
fn a_noted_snapshot_is_settled_when_it_is_forgotten_or_gone_and_kept_when_a_guard_says_no() {
    let (mut repo, id) = with_a_snapshot();
    let pin = repo.pin();
    repo.note_incomplete(id.clone());
    repo.note_incomplete(id.clone());
    repo.note_incomplete(absent());
    assert_eq!(
        repo.incomplete().unwrap(),
        [id.clone(), absent()],
        "once each"
    );

    let wrong = RepoPin {
        id: RepoId::new(&"2".repeat(64)).unwrap(),
        device: pin.device,
    };
    let guarded = repo.settle_incomplete(&wrong).unwrap();
    assert_eq!(guarded.kept, [id.clone(), absent()]);
    assert_eq!(repo.snapshots().unwrap().len(), 1);

    let settled = repo.settle_incomplete(&pin).unwrap();
    assert_eq!(
        settled,
        Settled {
            forgotten: vec![id],
            gone: vec![absent()],
            kept: vec![]
        }
    );
    assert!(repo.snapshots().unwrap().is_empty() && repo.incomplete().unwrap().is_empty());
}

#[test]
fn a_prune_takes_what_a_test_left_unused_once_and_stops_at_the_guards() {
    let (mut repo, _) = with_a_snapshot();
    let pin = repo.pin();
    repo.leave_unused(4096);
    let wrong = RepoPin {
        id: RepoId::new(&"2".repeat(64)).unwrap(),
        device: pin.device,
    };
    assert_eq!(
        repo.prune(&wrong).unwrap(),
        Pruned::Skipped(Skip::WrongRepository)
    );
    let Pruned::Done(summary) = repo.prune(&pin).unwrap() else {
        panic!("the guards should pass");
    };
    assert_eq!((summary.packs_removed, summary.bytes_removed), (1, 4096));
    let Pruned::Done(again) = repo.prune(&pin).unwrap() else {
        panic!("the guards should pass");
    };
    assert_eq!((again.packs_removed, again.bytes_removed), (0, 0));
}
