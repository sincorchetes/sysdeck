//! A run on a subvolume: check and pin, snapshot, check again, mount read-only, copy, check again, and
//! the cleanup that is unconditional.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use sysdeck_backup_btrfs::{Cause, Change, Limits, Refusal, Resource};
use sysdeck_backup_snap::{Copied, CopyFailure, RunnerError};

fn nothing_left(btrfs: &sysdeck_backup_btrfs::FakeBtrfs) {
    assert!(btrfs.snapshots().is_empty(), "{:?}", btrfs.snapshots());
    assert!(btrfs.mounts().is_empty(), "{:?}", btrfs.mounts());
}

#[test]
fn a_run_that_goes_well_copies_the_mounted_snapshot_and_leaves_nothing() {
    let mut btrfs = btrfs();
    let mut capture = good();
    let report = run_with(&mut btrfs, &mut capture);
    assert_eq!(report.outcome, Ok(receipt()));
    assert!(report.clean());
    nothing_left(&btrfs);
    assert_eq!(
        steps(&btrfs),
        [
            "mount_top",
            "inspect",
            "inspect",
            "create",
            "inspect",
            "mount_snapshot",
            "unmount",
            "mount_top",
            "ours",
            "unmount",
            "destroy",
            "unmount"
        ],
        "the top level, the checks, the snapshot, the check again, the mount, the top let go for the \
         copy and mounted again, and the cleanup in order"
    );
    assert_eq!(
        capture.seen,
        Some(std::path::PathBuf::from(format!(
            "{RUN_DIR}/00000000000000ab"
        ))),
        "the copy is from the mount of the run"
    );
}

#[test]
fn each_refusal_is_said_with_its_cause_and_nothing_is_made() {
    let cases = [
        (
            plain_with(|i| i.writable = false),
            Refusal::ReadOnlyFilesystem,
        ),
        (plain_with(|i| i.missing = 1), Refusal::DeviceMissing),
        (plain_with(|i| i.nested = 1), Refusal::NestedSubvolumes),
        (plain_with(|i| i.mounted_inside = 1), Refusal::MountedInside),
        (plain_with(|i| i.free = 268_435_455), Refusal::NoSpace),
        (
            plain_with(|i| {
                i.metadata_free = 33_554_431;
                i.unallocated = 268_435_455;
            }),
            Refusal::NoMetadataSpace,
        ),
    ];
    for (inspection, refusal) in cases {
        let mut btrfs = sysdeck_backup_btrfs::FakeBtrfs::new().with_subvolume(
            &fs(),
            &path("@home"),
            inspection,
        );
        let report = run_with(&mut btrfs, &mut good());
        assert_eq!(report.outcome, Err(Cause::Refused(refusal)), "{refusal:?}");
        assert!(report.left.is_empty());
        nothing_left(&btrfs);
        assert!(
            !btrfs.log.iter().any(|l| l.starts_with("create")),
            "{refusal:?}"
        );
    }
}

fn plain_with(
    change: impl FnOnce(&mut sysdeck_backup_btrfs::Inspection),
) -> sysdeck_backup_btrfs::Inspection {
    let mut inspection = plain();
    change(&mut inspection);
    inspection
}

#[test]
fn the_limits_are_exact_and_each_one_is_checked_by_itself() {
    let exactly = |change: &dyn Fn(&mut sysdeck_backup_btrfs::Inspection)| {
        let mut btrfs = sysdeck_backup_btrfs::FakeBtrfs::new().with_subvolume(
            &fs(),
            &path("@home"),
            plain_with(change),
        );
        run_with(&mut btrfs, &mut good()).outcome
    };
    assert_eq!(exactly(&|i| i.free = 268_435_456), Ok(receipt()));
    assert_eq!(
        exactly(&|i| {
            i.metadata_free = 33_554_432;
            i.unallocated = 0;
        }),
        Ok(receipt())
    );
    assert_eq!(
        exactly(&|i| {
            i.metadata_free = 0;
            i.unallocated = 268_435_456;
        }),
        Ok(receipt()),
        "room for a new chunk is room"
    );
    assert_eq!(Limits::default().min_free, 268_435_456);
    assert_eq!(Limits::default().min_metadata, 33_554_432);
}

#[test]
fn a_subvolume_that_is_not_a_subvolume_or_not_the_pinned_one_is_told_apart() {
    let mut empty = sysdeck_backup_btrfs::FakeBtrfs::new();
    empty = empty.with_subvolume(&fs(), &path("other"), plain());
    let report = run_with(&mut empty, &mut good());
    assert_eq!(report.outcome, Err(Cause::Refused(Refusal::NotASubvolume)));
    nothing_left(&empty);
    let mut changed = sysdeck_backup_btrfs::FakeBtrfs::new().with_subvolume(
        &fs(),
        &path("@home"),
        plain_with(|i| i.uuid = uuid(NESTED)),
    );
    let report = run_with(&mut changed, &mut good());
    assert_eq!(report.outcome, Err(Cause::Changed));
    nothing_left(&changed);
    let mut broken = btrfs();
    broken.fail("inspect", RunnerError::Failed);
    assert_eq!(
        run_with(&mut broken, &mut good()).outcome,
        Err(Cause::Inspect)
    );
    nothing_left(&broken);
}

#[test]
fn each_step_that_fails_stops_the_run_and_gives_back_what_was_reached() {
    let cases = [
        ("mount_top", Cause::Top),
        ("create", Cause::Create),
        ("mount_snapshot", Cause::Mount),
    ];
    for (step, cause) in cases {
        let mut btrfs = btrfs();
        btrfs.fail(step, RunnerError::Failed);
        let report = run_with(&mut btrfs, &mut good());
        assert_eq!(report.outcome, Err(cause), "{step}");
        assert!(report.left.is_empty(), "{step}: {:?}", report.left);
        nothing_left(&btrfs);
    }
}

#[test]
fn a_subvolume_made_again_is_not_the_one_that_was_pinned_at_any_of_the_three_readings() {
    for nth in [1, 2, 3] {
        let mut btrfs = btrfs();
        btrfs.change_at("inspect", nth, &fs(), &path("@home"), Change::Replaced);
        let report = run_with(&mut btrfs, &mut good());
        assert_eq!(report.outcome, Err(Cause::Changed), "reading {nth}");
        assert!(report.left.is_empty());
        nothing_left(&btrfs);
    }
}

#[test]
fn what_comes_to_be_inside_while_the_snapshot_is_made_stops_the_run_and_the_snapshot_goes() {
    for change in [Change::Nested, Change::MountedInside] {
        let mut btrfs = btrfs();
        // The third reading is the one after the snapshot.
        btrfs.change_at("create", 1, &fs(), &path("@home"), change);
        let mut capture = good();
        let report = run_with(&mut btrfs, &mut capture);
        assert_eq!(report.outcome, Err(Cause::NestedAppeared), "{change:?}");
        assert!(report.left.is_empty());
        nothing_left(&btrfs);
        assert_eq!(
            capture.seen, None,
            "nothing is copied from a snapshot that has a hole"
        );
        assert!(!btrfs.log.iter().any(|l| l.starts_with("mount_snapshot")));
    }
}

#[test]
fn a_copy_that_fails_gives_everything_back_and_says_why() {
    for failure in [
        CopyFailure::Failed,
        CopyFailure::Busy,
        CopyFailure::Unreadable,
    ] {
        let mut btrfs = btrfs();
        let mut capture = good();
        capture.end = Err(failure);
        let report = run_with(&mut btrfs, &mut capture);
        assert_eq!(report.outcome, Err(Cause::Copy(failure)));
        assert!(report.left.is_empty());
        nothing_left(&btrfs);
    }
}

#[test]
fn a_snapshot_that_is_not_there_after_the_copy_is_not_a_good_copy() {
    let mut btrfs = btrfs();
    btrfs.vanish_at("ours", 1);
    let report = run_with(&mut btrfs, &mut good());
    assert_eq!(report.outcome, Err(Cause::Changed));
    nothing_left(&btrfs);
    let mut unreadable = self::btrfs();
    unreadable.fail("ours", RunnerError::Failed);
    let report = run_with(&mut unreadable, &mut good());
    assert_eq!(report.outcome, Err(Cause::Changed));
    assert!(matches!(report.outcome, Err(Cause::Changed)) && report.outcome != Ok(Copied::Nothing));
}

#[test]
fn what_cannot_be_given_back_is_said_in_the_order_it_is_given_and_what_is_given_is_not() {
    let mut btrfs = btrfs();
    btrfs.fail("unmount", RunnerError::Busy);
    let mut capture = good();
    let report = run_with(&mut btrfs, &mut capture);
    // The top level cannot be let go, so the class that copies would see all the file system.
    assert_eq!(
        report.outcome,
        Err(Cause::Top),
        "no copy with the top level mounted"
    );
    assert_eq!(capture.seen, None);
    assert!(!report.clean(), "a run that leaves something is not clean");
    let what: Vec<(Resource, RunnerError)> =
        report.left.iter().map(|l| (l.resource, l.why)).collect();
    assert_eq!(
        what,
        [
            (Resource::Mount, RunnerError::Busy),
            (Resource::Snapshot, RunnerError::Busy),
            (Resource::Top, RunnerError::Busy)
        ],
        "a snapshot that is still mounted cannot be destroyed, and each is told"
    );
    btrfs.heal("unmount");
    let mut busy = self::btrfs();
    busy.fail("destroy", RunnerError::Busy);
    let report = run_with(&mut busy, &mut good());
    let what: Vec<Resource> = report.left.iter().map(|l| l.resource).collect();
    assert_eq!(what, [Resource::Snapshot]);
    assert_eq!(busy.snapshots().len(), 1, "it is there for the sweep");
}

#[test]
fn a_snapshot_that_is_gone_when_it_is_given_back_is_not_a_leftover() {
    let mut btrfs = btrfs();
    btrfs.vanish_at("mount_snapshot", 1);
    let report = run_with(&mut btrfs, &mut good());
    assert_eq!(report.outcome, Err(Cause::Mount), "{report:?}");
    assert!(report.left.is_empty());
}

#[test]
fn the_top_level_of_a_run_is_mounted_in_the_folder_of_the_runs_under_its_own_name() {
    assert_eq!(config().top_of(sysdeck_backup_snap::RunId::new(RUN)), top());
    assert_eq!(
        config().top_of(sysdeck_backup_snap::RunId::new(0x1234)),
        std::path::PathBuf::from("/run/sysdeck-backup-mnt/0000000000001234-top")
    );
    let mut btrfs = btrfs();
    run_with(&mut btrfs, &mut good());
    assert_eq!(
        btrfs.log[0],
        format!("mount_top {FS} {RUN_DIR}/00000000000000ab-top")
    );
    assert!(
        btrfs
            .log
            .contains(&format!("mount_snapshot {NAME} {RUN_DIR}/00000000000000ab")),
        "{:?}",
        btrfs.log
    );
}
