#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;

use sysdeck_backup_capture::{Outcome, Policy, Report, Step, maintain};
use sysdeck_backup_repo::{
    BackupSpec, CheckReport, FakeRepository, KeepPolicy, Password, Repository, RusticRepository,
    Settled, Skip, SourceRoot,
};
use sysdeck_testutil::TempDir;

fn keep_last(n: u32) -> Policy {
    Policy {
        keep: Some(KeepPolicy::new(n, 0, 0, 0, 0).unwrap()),
        check_percent: 0,
        restore_files: 0,
    }
}

fn fake_with_snapshots(n: usize) -> FakeRepository {
    let mut repo = FakeRepository::init(&Password::new("a test password".into()).unwrap());
    let root = SourceRoot::new("/data").unwrap();
    for round in 0..n {
        repo.seed(&root, &[("f", format!("round {round}").as_bytes())]);
        repo.backup(&BackupSpec::new(root.clone())).unwrap();
    }
    repo
}

#[test]
fn a_round_settles_forgets_prunes_and_checks_in_that_order() {
    let mut repo = fake_with_snapshots(3);
    let all = repo.snapshots().unwrap();
    repo.note_incomplete(all[2].id.clone());
    repo.leave_unused(4096);
    let pin = repo.pin();
    let report = maintain(&mut repo, &pin, &keep_last(1)).unwrap();
    assert_eq!(
        report.settled,
        Step::Done(Settled {
            forgotten: vec![all[2].id.clone()],
            ..Settled::default()
        }),
        "the incomplete one goes first, so that retention does not count it"
    );
    assert_eq!(
        report.retention,
        Step::Done(1),
        "of the two that were left, one is forgotten"
    );
    let Step::Done(pruned) = &report.pruned else {
        panic!("{report:?}");
    };
    assert_eq!((pruned.packs_removed, pruned.bytes_removed), (1, 4096));
    assert_eq!(report.checked, Step::Done(CheckReport::default()));
    assert_eq!(report.outcome(), Outcome::Well);
    assert_eq!(repo.snapshots().unwrap(), [all[1].clone()]);
}

#[test]
fn without_a_policy_nothing_is_forgotten_but_the_rest_is_done() {
    let mut repo = fake_with_snapshots(3);
    let pin = repo.pin();
    let report = maintain(&mut repo, &pin, &Policy::default()).unwrap();
    assert_eq!(report.retention, Step::NotRun);
    assert!(matches!(report.pruned, Step::Done(_)) && matches!(report.checked, Step::Done(_)));
    assert_eq!(repo.snapshots().unwrap().len(), 3);
    assert_eq!(report.outcome(), Outcome::Well);
}

#[test]
fn an_incomplete_snapshot_that_cannot_be_forgotten_is_for_somebody_to_look_at() {
    let mut repo = fake_with_snapshots(2);
    let id = repo.snapshots().unwrap()[1].id.clone();
    repo.note_incomplete(id.clone());
    repo.lose_marker();
    let pin = repo.pin();
    let report = maintain(&mut repo, &pin, &keep_last(1)).unwrap();
    assert_eq!(
        report.settled,
        Step::Done(Settled {
            kept: vec![id],
            ..Settled::default()
        })
    );
    assert_eq!(
        report.retention,
        Step::Skipped(Skip::MarkerMissing),
        "a guard stops the round there"
    );
    assert_eq!(
        (report.pruned.clone(), report.checked.clone()),
        (Step::NotRun, Step::NotRun)
    );
    assert_eq!(report.outcome(), Outcome::Attention);
    assert_eq!(repo.snapshots().unwrap().len(), 2, "nothing was forgotten");
}

#[test]
fn a_check_that_finds_errors_is_for_somebody_to_look_at() {
    let mut repo = fake_with_snapshots(1);
    let pin = repo.pin();
    repo.damage();
    let report = maintain(&mut repo, &pin, &Policy::default()).unwrap();
    assert_eq!(report.pruned, Step::Skipped(Skip::CheckFailed));
    assert_eq!(report.outcome(), Outcome::Attention);
}

#[test]
fn the_share_of_a_check_is_asked_of_the_repository() {
    let mut repo = fake_with_snapshots(1);
    let pin = repo.pin();
    let policy = Policy {
        keep: None,
        check_percent: 50,
        restore_files: 0,
    };
    let report = maintain(&mut repo, &pin, &policy).unwrap();
    assert!(matches!(report.checked, Step::Done(_)));
}

fn real() -> (TempDir, RusticRepository) {
    let dir = TempDir::new("maintenance");
    let folder =
        sysdeck_backup_repo::RepoPath::new(dir.path().join("repo").to_str().unwrap()).unwrap();
    let repo =
        RusticRepository::init(&folder, &Password::new("a test password".into()).unwrap()).unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    (dir, repo)
}

fn back_up(dir: &TempDir, repo: &mut RusticRepository, round: u8) {
    let data: Vec<u8> = (0..100_000u32)
        .map(|i| {
            (i.wrapping_mul(2_654_435_761)
                .wrapping_add(u32::from(round) * 977)
                >> 11) as u8
        })
        .collect();
    fs::write(dir.path().join("src/f"), data).unwrap();
    let root = SourceRoot::new(dir.path().join("src").to_str().unwrap()).unwrap();
    repo.backup(&BackupSpec::new(root)).unwrap();
}

#[test]
fn on_a_real_repository_the_round_frees_what_it_forgets_and_leaves_it_whole() {
    let (dir, mut repo) = real();
    for round in 0..3 {
        back_up(&dir, &mut repo, round);
    }
    let pin = repo.pin();
    let policy = Policy {
        keep: Some(KeepPolicy::new(1, 0, 0, 0, 0).unwrap()),
        check_percent: 100,
        restore_files: 0,
    };
    let report = maintain(&mut repo, &pin, &policy).unwrap();
    assert_eq!(report.retention, Step::Done(2));
    let Step::Done(pruned) = &report.pruned else {
        panic!("{report:?}");
    };
    assert!(
        pruned.packs_removed > 0 && pruned.bytes_removed > 10_000,
        "the data of two snapshots is gone: {pruned:?}"
    );
    assert_eq!(
        report.checked,
        Step::Done(CheckReport::default()),
        "read in full and clean"
    );
    assert_eq!(report.outcome(), Outcome::Well);
    assert_eq!(repo.snapshots().unwrap().len(), 1);
}

#[test]
fn a_repository_that_a_copy_holds_is_tried_again_later_and_nothing_is_touched() {
    let (dir, mut repo) = real();
    for round in 0..2 {
        back_up(&dir, &mut repo, round);
    }
    let pin = repo.pin();
    let holder = fs::File::options()
        .create(true)
        .append(true)
        .open(dir.path().join("repo/sysdeck-lock"))
        .unwrap();
    holder.lock_shared().unwrap();
    let report = maintain(&mut repo, &pin, &keep_last(1)).unwrap();
    assert_eq!(
        report.settled,
        Step::Done(Settled::default()),
        "none was noted: there is nothing to hold"
    );
    assert_eq!(report.retention, Step::Skipped(Skip::Locked));
    assert_eq!(report.outcome(), Outcome::Later);
    assert_eq!(repo.snapshots().unwrap().len(), 2);
    drop(holder);
    let report = maintain(&mut repo, &pin, &keep_last(1)).unwrap();
    assert_eq!(report.outcome(), Outcome::Well);
    assert_eq!(repo.snapshots().unwrap().len(), 1);
}

fn quiet() -> Report {
    Report {
        settled: Step::Done(Settled::default()),
        retention: Step::Done(0),
        pruned: Step::Done(Default::default()),
        checked: Step::Done(CheckReport::default()),
        restored: Step::NotRun,
    }
}

#[test]
fn each_thing_that_holds_a_round_up_is_a_reason_to_try_later_and_none_is_a_failure() {
    assert_eq!(quiet().outcome(), Outcome::Well);
    let laters = [
        Report {
            settled: Step::Busy,
            ..quiet()
        },
        Report {
            retention: Step::Busy,
            ..quiet()
        },
        Report {
            retention: Step::Skipped(Skip::Locked),
            ..quiet()
        },
        Report {
            pruned: Step::Busy,
            ..quiet()
        },
        Report {
            pruned: Step::Skipped(Skip::Locked),
            ..quiet()
        },
    ];
    for (n, report) in laters.iter().enumerate() {
        assert_eq!(report.outcome(), Outcome::Later, "{n}: {report:?}");
    }
}

#[test]
fn each_thing_for_somebody_to_look_at_is_one_and_it_wins_over_trying_later() {
    let damaged = CheckReport {
        errors: 1,
        warnings: 0,
    };
    let attentions = [
        Report {
            settled: Step::Done(Settled {
                kept: vec![sysdeck_backup_repo::SnapshotId::new(&"1".repeat(64)).unwrap()],
                ..Settled::default()
            }),
            ..quiet()
        },
        Report {
            retention: Step::Skipped(Skip::WrongDevice),
            ..quiet()
        },
        Report {
            pruned: Step::Skipped(Skip::MarkerMissing),
            ..quiet()
        },
        Report {
            checked: Step::Done(damaged),
            ..quiet()
        },
    ];
    for (n, report) in attentions.iter().enumerate() {
        assert_eq!(report.outcome(), Outcome::Attention, "{n}: {report:?}");
    }
    let both = Report {
        retention: Step::Skipped(Skip::WrongDevice),
        pruned: Step::Busy,
        ..quiet()
    };
    assert_eq!(both.outcome(), Outcome::Attention);
}
