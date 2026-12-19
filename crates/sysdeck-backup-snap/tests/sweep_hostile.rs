#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::PathBuf;

use common::yard::*;
use sysdeck_backup_snap::*;

#[test]
fn a_forged_journal_cannot_make_the_sweep_touch_a_volume() {
    let mut yard = Yard::new();
    yard.runner.seed("data", false, None);
    yard.runner.seed("data-snap", true, None);
    let aimed = owned(10, Some(PathBuf::from("/")));
    yard.journal.entries.insert(RunId::new(10), aimed);
    let report = yard.sweep().unwrap();
    assert!(report.removed.is_empty() && report.unmounted.is_empty());
    assert_eq!(yard.runner.snapshots().len(), 2);
    assert_eq!(
        report.journals_cleared, 1,
        "an entry with nothing of ours behind it just goes"
    );
}

#[test]
fn a_flooded_journal_costs_a_bounded_look_and_blocks_nothing() {
    let mut yard = Yard::new();
    yard.killed_run(11);
    for run in 1000..1000 + 3 * MAX_JOURNALS as u64 {
        yard.journal
            .entries
            .insert(RunId::new(run), owned(run, None));
    }
    let report = yard.sweep().unwrap();
    assert_eq!(
        report.removed.len(),
        1,
        "the real leftover is taken all the same"
    );
    assert_eq!(
        report.journals_cleared + report.journals_ignored,
        3 * MAX_JOURNALS + 1
    );
    assert_eq!(report.journals_ignored, 2 * MAX_JOURNALS + 1);
    assert_eq!(yard.journal.entries.len(), report.journals_ignored);
}

#[test]
fn a_journal_that_cannot_be_read_or_cleared_is_not_a_failure_of_the_sweep() {
    let mut yard = Yard::new();
    yard.killed_run(12);
    yard.journal.unreadable = true;
    let report = yard.sweep().unwrap();
    assert_eq!(report.removed.len(), 1);
    assert_eq!(report.journals_cleared, 0);
    yard.journal.unreadable = false;
    yard.journal.broken = true;
    assert_eq!(yard.sweep().unwrap().journals_cleared, 0);
    assert_eq!(yard.journal.entries.len(), 1);
}

#[test]
fn more_volumes_than_the_bound_are_refused_whole() {
    let mut yard = Yard::new();
    for n in 0..=MAX_SEEN as u64 {
        yard.runner.seed(&format!("lv{n}"), false, None);
    }
    yard.runner.seed(&ours(13), true, None);
    assert_eq!(yard.sweep(), Err(SweepError::TooMany));
    assert!(yard.runner.snapshots().contains(&ours(13)));
}

#[test]
fn exactly_the_bound_is_still_a_listing() {
    let mut yard = Yard::new();
    for n in 1..MAX_SEEN as u64 {
        yard.runner.seed(&format!("lv{n}"), false, None);
    }
    yard.runner.seed(&ours(13), true, None);
    assert_eq!(yard.runner.list().unwrap().len(), MAX_SEEN);
    assert_eq!(yard.sweep().unwrap().removed.len(), 1);
}

#[test]
fn two_volumes_never_share_a_uuid() {
    let mut yard = Yard::new();
    yard.runner.seed("a", false, None);
    yard.runner.seed("b", false, None);
    let seen = yard.runner.list().unwrap();
    assert_ne!(seen[0].uuid, seen[1].uuid);
}
