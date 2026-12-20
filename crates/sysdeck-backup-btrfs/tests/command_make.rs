//! The runner makes a snapshot: in our folder, where nothing is, and read again.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use sysdeck_backup_btrfs::{
    BtrfsRunner, Call, CommandRunner, ExecError, FakeExec, FakeHost, Output, SnapRef,
};
use sysdeck_backup_snap::RunnerError;

// --- create ---------------------------------------------------------------------------------------

fn creating(before: &str, made: Result<Output, ExecError>, shown: Option<String>) -> Runner {
    let mut exec = FakeExec::new().expect(Call::list(&top()).unwrap(), ok(before));
    exec = exec.expect(
        Call::snapshot(&on_top("@home"), &snap_path()).unwrap(),
        made,
    );
    if let Some(text) = shown {
        exec = exec.expect(Call::show(&snap_path()).unwrap(), ok(&text));
    }
    runner(exec, &table(""))
}

fn create(r: &mut Runner) -> Result<SnapRef, RunnerError> {
    r.create(&top(), &fs(), &path("@home"), &plain().pin(), &name())
}

#[test]
fn a_snapshot_is_made_in_our_folder_where_nothing_is_and_read_again() {
    let shown = show_snapshot(HOME, "readonly", 259, SNAP);
    let mut r = creating(
        &listed(256, "-", HOME, "@home"),
        ok("Create readonly snapshot\n"),
        Some(shown),
    );
    let made = create(&mut r).unwrap();
    assert_eq!(
        (made.id, &made.uuid, &made.parent),
        (259, &uuid(SNAP), &uuid(HOME))
    );
    assert_eq!((&made.fs, &made.name), (&fs(), &name()));
    let (exec, host) = r.into_parts();
    assert!(exec.unexpected.is_empty() && exec.left() == 0);
    assert_eq!(host.folders, [top().join(".sysdeck-backup")]);
}

#[test]
fn a_name_that_is_there_is_never_made_over_because_btrfs_would_make_it_inside() {
    let before = format!(
        "{}{}",
        listed(256, "-", HOME, "@home"),
        listed(259, HOME, SNAP, &format!(".sysdeck-backup/{NAME}"))
    );
    let exec = FakeExec::new().expect(Call::list(&top()).unwrap(), ok(&before));
    let mut r = runner(exec, &table(""));
    assert_eq!(create(&mut r), Err(RunnerError::Busy));
    done(r);
}

#[test]
fn a_subvolume_that_is_not_the_one_that_was_seen_is_not_made_a_snapshot_of() {
    for before in [
        listed(256, "-", NESTED, "@home"),
        listed(999, "-", HOME, "@home"),
        listed(256, "-", HOME, "@other"),
    ] {
        let exec = FakeExec::new().expect(Call::list(&top()).unwrap(), ok(&before));
        let mut r = runner(exec, &table(""));
        assert_eq!(create(&mut r), Err(RunnerError::Failed), "{before}");
        done(r);
    }
}

#[test]
fn what_was_made_is_checked_and_what_is_not_what_was_asked_for_is_a_failure() {
    let before = listed(256, "-", HOME, "@home");
    let wrong = [
        show_snapshot(HOME, "-", 259, SNAP),
        show_snapshot(NESTED, "readonly", 259, SNAP),
        show_snapshot("-", "readonly", 259, SNAP),
        show_snapshot(HOME, "readonly", 259, HOME),
        show_snapshot(HOME, "readonly", 259, SNAP).replace(
            &format!(".sysdeck-backup/{NAME}\n        Name"),
            &format!(".sysdeck-backup/{NAME}/@home\n        Name"),
        ),
        "nothing".to_owned(),
    ];
    for (n, text) in wrong.into_iter().enumerate() {
        let mut r = creating(&before, ok(""), Some(text));
        assert_eq!(create(&mut r), Err(RunnerError::Failed), "case {n}");
    }
    let mut r = creating(&before, failed(), None);
    assert_eq!(create(&mut r), Err(RunnerError::Failed));
    let mut r = creating(&before, Err(ExecError::TimedOut), None);
    assert_eq!(create(&mut r), Err(RunnerError::TimedOut));
}

#[test]
fn a_folder_that_is_not_as_it_has_to_be_stops_the_snapshot_before_any_command() {
    let mut r = CommandRunner::new(
        FakeExec::new(),
        FakeHost {
            refuses_folder: true,
            ..FakeHost::default()
        },
    );
    assert_eq!(create(&mut r), Err(RunnerError::Failed));
    let (exec, _) = r.into_parts();
    assert!(exec.seen.is_empty());
}
