#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;

use common::*;
use sysdeck_backup_cycle::{Trial, run_cycle};
use sysdeck_backup_snap::*;
use sysdeck_backup_state::{Outcome, VolumeState, read};
use sysdeck_backup_wire::CycleRequest;

struct Copying(Result<Copied, CopyFailure>);

impl Capture for Copying {
    fn copy(&mut self, _: &Path, _: &mut dyn FnMut() -> bool) -> Result<Copied, CopyFailure> {
        self.0.clone()
    }
}

fn receipt() -> Copied {
    Copied::Snapshot(Receipt::new(&"a".repeat(64)).unwrap())
}

fn go(world: &World, id: u64, at: u64, capture: &mut impl Capture) -> Option<Report> {
    let request = CycleRequest {
        vg: name("vg0"),
        lv: name("data"),
    };
    run_cycle(
        &world.paths,
        &request,
        RunId::new(id),
        at,
        Vec::new(),
        capture,
    )
}

fn record(world: &World) -> Option<VolumeState> {
    read(&world.paths.history, &name("vg0"), &name("data")).unwrap()
}

#[test]
fn a_copy_that_was_made_is_remembered_with_the_time_it_ended() {
    let world = World::new("vg0/data\n");
    go(&world, 0xab, NOW, &mut Copying(Ok(receipt())));
    let state = record(&world).expect("a record");
    assert_eq!(state.ok, Some(NOW));
    assert_eq!(state.last, Some((NOW, Outcome::Done)));
    assert_eq!(state.failed, None);
}

#[test]
fn a_run_that_failed_is_remembered_as_failed_and_keeps_the_last_good_copy() {
    let world = World::new("vg0/data\n");
    go(&world, 0xab, NOW, &mut Copying(Ok(receipt())));
    go(
        &world,
        0xac,
        NOW + 100,
        &mut Copying(Err(CopyFailure::Failed)),
    );
    let state = record(&world).unwrap();
    assert_eq!(
        state.ok,
        Some(NOW),
        "the good copy is still the last good one"
    );
    assert_eq!(state.failed, Some(NOW + 100));
    assert_eq!(state.last, Some((NOW + 100, Outcome::Failed)));
}

#[test]
fn a_repository_that_another_run_holds_is_busy_and_not_failed() {
    let world = World::new("vg0/data\n");
    go(&world, 0xab, NOW, &mut Copying(Err(CopyFailure::Busy)));
    let state = record(&world).unwrap();
    assert_eq!(state.last, Some((NOW, Outcome::Busy)));
    assert_eq!(state.failed, None);
}

#[test]
fn a_trial_and_a_run_that_did_not_begin_leave_no_record() {
    let world = World::new("vg0/data\n");
    go(&world, 0xab, NOW, &mut Trial);
    assert_eq!(record(&world), None, "a trial copies nothing");
    let other = World::new("vg0/home\n");
    go(&other, 0xab, NOW, &mut Copying(Ok(receipt())));
    assert_eq!(record(&other), None, "refused: it did not begin");
}

#[test]
fn a_record_that_cannot_be_written_does_not_spoil_a_good_run() {
    let world = World::new("vg0/data\n");
    std::fs::remove_dir(&world.paths.history).unwrap();
    let report = go(&world, 0xab, NOW, &mut Copying(Ok(receipt()))).unwrap();
    assert_eq!(report.end, State::Done);
}
