#![allow(clippy::unwrap_used)]

//! What the server does once machines are frozen: the wait for `thaw`, with the clock of the pass, and
//! every way it can end.

use sysdeck_backup_guest::{Outcome, Why};
use sysdeck_libvirt::HvError;

use super::fake::FakeWire;
use super::tests::{UID, asks, freeze_line, serving, volumes};
use super::*;
use crate::pass::HOLD_MS;
use crate::pass::tests::{ABORT, Rig, all, frozen_now, lock_is_free, record, rig, uuid};

const COST: u64 = 1_000;

/// Two machines, a freeze that takes a second each, and a client that has asked.
fn frozen_rig() -> Rig {
    let rig = rig(2);
    *rig.libvirt.freeze_cost.lock().unwrap() = COST;
    rig
}

fn run(rig: &Rig, wire: &mut FakeWire) -> Served {
    let (volumes, profile) = (volumes(), all(2, ABORT));
    serve(wire, &serving(rig, &volumes, &profile))
}

fn outcomes(rig: &Rig) -> Vec<Outcome> {
    record(rig).machines.iter().map(|line| line.1).collect()
}

#[test]
fn the_cycle_asks_for_the_thaw_and_everything_is_thawed_before_the_answer() {
    let rig = frozen_rig();
    let mut wire = asks().says("thaw");
    let served = run(&rig, &mut wire);
    assert_eq!(served, Served::Ended(Ended::Thawed));
    assert_eq!(wire.written, ["ready 2", "thawed"]);
    assert!(frozen_now(&rig).is_empty());
    assert!(lock_is_free(&rig));
    assert_eq!(
        outcomes(&rig),
        [Outcome::Frozen { partial: false }; 2],
        "the record says what was done"
    );
}

#[test]
fn the_wait_is_what_is_left_of_the_deadline_of_the_pass() {
    let rig = frozen_rig();
    let mut wire = asks().says("thaw");
    run(&rig, &mut wire);
    // The first freeze starts the 30 s; two freezes of a second each have gone by.
    assert_eq!(wire.budgets, [FIRST_LINE_MS, HOLD_MS - 2 * COST]);
}

#[test]
fn a_cycle_that_goes_leaves_nothing_frozen_and_no_copy_to_believe() {
    let rig = frozen_rig();
    let mut wire = asks();
    let served = run(&rig, &mut wire);
    assert_eq!(served, Served::Ended(Ended::ConnectionClosed));
    assert_eq!(wire.written, ["ready 2"], "nobody is there to be told");
    assert!(frozen_now(&rig).is_empty());
    assert!(lock_is_free(&rig));
    assert_eq!(outcomes(&rig), [Outcome::CrashConsistent(Why::Failed); 2]);
}

#[test]
fn a_cycle_that_does_not_say_thaw_in_time_is_thawed_by_the_watchdog() {
    let rig = frozen_rig();
    let mut wire = asks().then(Err(WireError::Timeout));
    let served = run(&rig, &mut wire);
    assert_eq!(served, Served::Ended(Ended::Deadline));
    assert_eq!(wire.written, ["ready 2", "deadline"]);
    assert!(frozen_now(&rig).is_empty());
    assert_eq!(outcomes(&rig), [Outcome::CrashConsistent(Why::TimedOut); 2]);
}

#[test]
fn anything_but_thaw_is_a_cycle_that_cannot_be_believed() {
    let lines = [
        Ok(Line::Text(freeze_line())),
        Ok(Line::Text("thaw now".to_owned())),
        Ok(Line::Text(String::new())),
        Err(WireError::TooLong),
        Err(WireError::NotText),
        Err(WireError::Io),
    ];
    for read in lines {
        let rig = frozen_rig();
        let mut wire = asks().then(read.clone());
        let served = run(&rig, &mut wire);
        assert_eq!(served, Served::Ended(Ended::ConnectionClosed), "{read:?}");
        assert_eq!(wire.written, ["ready 2"]);
        assert!(frozen_now(&rig).is_empty());
    }
}

#[test]
fn a_cycle_that_cannot_be_told_that_the_machines_are_frozen_gets_them_thawed() {
    let rig = frozen_rig();
    let mut wire = asks().says("thaw").fails_to_write(0);
    let served = run(&rig, &mut wire);
    assert_eq!(served, Served::Ended(Ended::ConnectionClosed));
    assert!(wire.written.is_empty());
    assert_eq!(wire.budgets, [FIRST_LINE_MS], "the cycle is not waited for");
    assert!(frozen_now(&rig).is_empty());
}

#[test]
fn a_last_line_that_cannot_be_written_changes_nothing_that_was_done() {
    let rig = frozen_rig();
    let mut wire = asks().says("thaw").fails_to_write(1);
    let served = run(&rig, &mut wire);
    assert_eq!(served, Served::Ended(Ended::Thawed));
    assert!(frozen_now(&rig).is_empty());
}

#[test]
fn a_machine_that_could_not_be_thawed_is_counted_in_the_answer() {
    let rig = frozen_rig();
    rig.libvirt.fail_thaw(
        uuid(0),
        &[HvError::TimedOut, HvError::TimedOut, HvError::TimedOut],
    );
    let mut wire = asks().says("thaw");
    let served = run(&rig, &mut wire);
    assert_eq!(served, Served::Ended(Ended::Thawed));
    assert_eq!(wire.written, ["ready 2", "thaw_failed 1"]);
    assert!(outcomes(&rig).contains(&Outcome::ThawFailed));
}

#[test]
fn nobody_but_the_user_of_the_socket_gets_to_the_thaw() {
    let rig = frozen_rig();
    let mut wire = FakeWire::from_uid(UID + 1)
        .says(&freeze_line())
        .says("thaw");
    let served = run(&rig, &mut wire);
    assert_eq!(served, Served::Refused(Refusal::Peer));
    assert!(frozen_now(&rig).is_empty());
    assert!(rig.libvirt.calls().is_empty());
}
