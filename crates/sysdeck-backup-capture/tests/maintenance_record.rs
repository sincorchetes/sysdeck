#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_capture::{Outcome, Policy, Report, Step, Tested, maintain, parse_policy};
use sysdeck_backup_repo::{
    BackupSpec, CheckReport, FakeRepository, Password, Record, Repository, Settled, Skip,
    SourceRoot,
};
use sysdeck_backup_state::{How, Maintained, Verdict};

fn quiet() -> Report {
    Report {
        settled: Step::Done(Settled::default()),
        retention: Step::Done(0),
        pruned: Step::Done(Default::default()),
        checked: Step::Done(CheckReport::default()),
        restored: Step::NotRun,
    }
}

fn record(report: &Report) -> Maintained {
    report.record(77)
}

fn tested(failed: u32) -> Step<Tested> {
    Step::Done(Tested {
        files: 3,
        bytes: 30,
        failed,
    })
}

#[test]
fn a_round_that_went_well_is_recorded_with_the_time_it_ended() {
    assert_eq!(
        record(&quiet()),
        Maintained {
            at: 77,
            how: How::Well,
            check: Verdict::Ok,
            restore: Verdict::NotRun
        }
    );
    let with_test = Report {
        restored: tested(0),
        ..quiet()
    };
    assert_eq!(record(&with_test).restore, Verdict::Ok);
    assert_eq!(with_test.outcome(), Outcome::Well);
}

#[test]
fn a_restore_test_that_failed_needs_somebody_and_is_recorded_apart_from_the_check() {
    let failed = Report {
        restored: tested(1),
        ..quiet()
    };
    assert_eq!(failed.outcome(), Outcome::Attention);
    let said = record(&failed);
    assert_eq!(
        (said.how, said.check, said.restore),
        (How::Attention, Verdict::Ok, Verdict::Failed)
    );
    assert!(said.is_failing());
}

#[test]
fn a_check_that_found_errors_is_recorded_apart_from_the_restore_test() {
    let found = Report {
        checked: Step::Done(CheckReport {
            errors: 2,
            warnings: 0,
        }),
        restored: tested(0),
        ..quiet()
    };
    let said = record(&found);
    assert_eq!(
        (said.how, said.check, said.restore),
        (How::Attention, Verdict::Failed, Verdict::Ok)
    );
    let warned = Report {
        checked: Step::Done(CheckReport {
            errors: 0,
            warnings: 1,
        }),
        ..quiet()
    };
    assert_eq!(
        record(&warned).check,
        Verdict::Ok,
        "a warning alone is not a failure"
    );
}

#[test]
fn the_structure_check_of_the_guards_is_a_check_that_failed() {
    for stopped in [
        Report {
            retention: Step::Skipped(Skip::CheckFailed),
            pruned: Step::NotRun,
            checked: Step::NotRun,
            ..quiet()
        },
        Report {
            pruned: Step::Skipped(Skip::CheckFailed),
            checked: Step::NotRun,
            ..quiet()
        },
    ] {
        let said = record(&stopped);
        assert_eq!((said.how, said.check), (How::Attention, Verdict::Failed));
        assert_eq!(said.restore, Verdict::NotRun);
    }
    let other_guard = Report {
        retention: Step::Skipped(Skip::MarkerMissing),
        pruned: Step::NotRun,
        checked: Step::NotRun,
        ..quiet()
    };
    let said = record(&other_guard);
    assert_eq!((said.how, said.check), (How::Attention, Verdict::NotRun));
}

#[test]
fn a_round_held_back_by_a_run_is_later_and_not_a_problem() {
    let held = Report {
        settled: Step::Busy,
        retention: Step::NotRun,
        pruned: Step::NotRun,
        checked: Step::NotRun,
        ..quiet()
    };
    let said = record(&held);
    assert_eq!(
        (said.how, said.check, said.restore),
        (How::Later, Verdict::NotRun, Verdict::NotRun)
    );
    assert!(!said.is_failing());
}

fn fake(records: &[(&str, Record)]) -> FakeRepository {
    let mut repo = FakeRepository::init(&Password::new("a test password".into()).unwrap());
    let root = SourceRoot::new("/data").unwrap();
    repo.seed_records(&root, records);
    repo.backup(&BackupSpec::new(root)).unwrap();
    repo
}

#[test]
fn the_round_reads_files_back_only_when_the_policy_asks() {
    let mut repo = fake(&[("a", Record::file(b"aaaa")), ("b", Record::file(b"bb"))]);
    let pin = repo.pin();
    let without = maintain(&mut repo, &pin, &Policy::default()).unwrap();
    assert_eq!(without.restored, Step::NotRun);
    let asking = parse_policy("restore_files=5\n").unwrap();
    let with = maintain(&mut repo, &pin, &asking).unwrap();
    assert_eq!(with.restored, tested_ok(2, 6));
    assert_eq!(with.outcome(), Outcome::Well);
}

fn tested_ok(files: u32, bytes: u64) -> Step<Tested> {
    Step::Done(Tested {
        files,
        bytes,
        failed: 0,
    })
}

#[test]
fn a_file_that_will_not_read_back_makes_the_round_one_for_somebody_to_look_at() {
    let mut repo = fake(&[
        ("a", Record::file(b"aaaa")),
        (
            "broken",
            Record {
                claimed: Some(9),
                ..Record::file(b"x")
            },
        ),
    ]);
    let pin = repo.pin();
    let policy = parse_policy("restore_files=5\n").unwrap();
    let report = maintain(&mut repo, &pin, &policy).unwrap();
    assert_eq!(
        report.restored,
        Step::Done(Tested {
            files: 2,
            bytes: 13,
            failed: 1
        })
    );
    assert_eq!(report.outcome(), Outcome::Attention);
    assert_eq!(record(&report).restore, Verdict::Failed);
}

#[test]
fn a_restore_test_that_found_nothing_to_read_does_not_say_that_all_is_well() {
    let nothing = Report {
        restored: Step::Done(Tested::default()),
        ..quiet()
    };
    assert_eq!(record(&nothing).restore, Verdict::NotRun);
    assert_eq!(
        nothing.outcome(),
        Outcome::Well,
        "and it is not a problem either"
    );
}
