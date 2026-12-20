//! A run against a ZFS in memory: the order of what it does, what it refuses before it makes anything,
//! and that whatever it made it gives back, whatever went wrong.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::PathBuf;

use sysdeck_backup_zfs::{CanMount, Cause, Cycle, FakeZfs, Inspection, Limits, Refusal};

use common::{GUID, config, dataset, good, plain, receipt, request, run_with, steps, zfs};

#[test]
fn a_run_that_goes_well_copies_the_mounted_snapshot_and_leaves_nothing() {
    let (mut zfs, mut capture) = (zfs(), good());
    let report = run_with(&mut zfs, &mut capture);
    assert_eq!(report.outcome, Ok(receipt()));
    assert!(report.clean(), "{report:?}");
    assert_eq!(
        capture.seen,
        Some(PathBuf::from("/run/sysdeck-backup/00000000000000ab"))
    );
    assert!(zfs.snapshots().is_empty() && zfs.mounts().is_empty());
    assert_eq!(
        steps(&zfs),
        [
            "inspect", "inspect", "create", "hold", "inspect", "mount", "ours", "unmount",
            "release", "destroy"
        ]
    );
}

#[test]
fn what_is_not_a_file_system_that_can_be_read_is_refused_before_anything_is_made() {
    let cases = [
        (
            Inspection {
                filesystem: false,
                ..plain()
            },
            Refusal::NotAFilesystem,
        ),
        (
            Inspection {
                canmount: CanMount::Off,
                ..plain()
            },
            Refusal::NotMountable,
        ),
        (
            Inspection {
                encrypted: true,
                key_loaded: false,
                ..plain()
            },
            Refusal::KeyUnavailable,
        ),
        (
            Inspection {
                available: 1024,
                ..plain()
            },
            Refusal::NoSpace,
        ),
    ];
    for (inspection, refusal) in cases {
        let mut zfs = FakeZfs::new().with_dataset(&dataset(), inspection);
        let report = run_with(&mut zfs, &mut good());
        assert_eq!(report.outcome, Err(Cause::Refused(refusal)));
        assert!(zfs.snapshots().is_empty() && report.left.is_empty());
        assert_eq!(
            steps(&zfs),
            ["inspect"],
            "nothing else was asked: {refusal:?}"
        );
    }
}

#[test]
fn an_encrypted_dataset_with_its_key_loaded_and_noauto_are_copied() {
    let loaded = Inspection {
        encrypted: true,
        key_loaded: true,
        canmount: CanMount::Noauto,
        ..plain()
    };
    let mut zfs = FakeZfs::new().with_dataset(&dataset(), loaded);
    assert!(run_with(&mut zfs, &mut good()).clean());
}

#[test]
fn the_room_limit_is_exact() {
    let limit = Limits::default().min_available;
    for (available, ok) in [(limit - 1, false), (limit, true)] {
        let mut zfs = FakeZfs::new().with_dataset(
            &dataset(),
            Inspection {
                available,
                ..plain()
            },
        );
        assert_eq!(
            run_with(&mut zfs, &mut good()).outcome.is_ok(),
            ok,
            "{available}"
        );
    }
}

#[test]
fn a_dataset_that_is_not_the_one_that_was_pinned_is_changed_at_each_of_the_three_readings() {
    let mut zfs = zfs();
    let mut wrong = request();
    wrong.pin = GUID + 1;
    let report = Cycle {
        config: &config(),
        runner: &mut zfs,
        capture: &mut good(),
    }
    .run(&wrong);
    assert_eq!(report.outcome, Err(Cause::Changed));
    assert!(
        zfs.snapshots().is_empty(),
        "nothing was made for another dataset"
    );
    for (nth, made_before) in [(2, false), (3, true)] {
        let mut zfs = zfs_with_swap(nth);
        let report = run_with(&mut zfs, &mut good());
        assert_eq!(report.outcome, Err(Cause::Changed), "reading {nth}");
        assert!(
            zfs.snapshots().is_empty(),
            "what was made is given back (before: {made_before})"
        );
        assert!(zfs.mounts().is_empty());
    }
}

fn zfs_with_swap(nth: usize) -> FakeZfs {
    let mut zfs = zfs();
    zfs.swap_at("inspect", nth, &dataset(), GUID + 9);
    zfs
}

#[test]
fn a_snapshot_that_is_not_there_when_the_copy_ends_is_not_a_copy_of_it() {
    // Somebody destroys it during the copy: the check after the copy reads it again.
    let mut zfs = zfs();
    zfs.vanish_at("ours", 1);
    let report = run_with(&mut zfs, &mut good());
    assert_eq!(report.outcome, Err(Cause::Changed));
    assert!(zfs.mounts().is_empty(), "and the mount is given back");
}

#[test]
fn the_default_room_is_256_mib() {
    assert_eq!(Limits::default().min_available, 256 * 1024 * 1024);
}
