#![allow(clippy::unwrap_used)]

//! What the server does with a connection before anything is frozen: who may ask, what is a request,
//! and what the answers are when nothing is held. Shared helpers for `tests_ends`.

use std::fs;
use std::sync::Mutex;

use sysdeck_libvirt::{FakeHypervisor, GuestFault, HvError, Unavailable};
use sysdeck_machine_spec::Connection;

use super::fake::FakeWire;
use super::*;
use crate::pass::tests::{ABORT, Rig, Scripted, journal, lock_is_free, rig, uuid, wanted};

pub(super) const UID: u32 = 1000;
pub(super) const RUN: u64 = crate::pass::tests::RUN;

pub(super) fn freeze_line() -> String {
    format!("freeze {RUN:016x} vg0/vms")
}

pub(super) fn volumes() -> VolumeList {
    VolumeList::parse("vg0/vms /var/lib/libvirt\n").unwrap()
}

pub(super) fn serving<'a>(
    rig: &'a Rig,
    volumes: &'a VolumeList,
    profile: &'a [Wanted],
) -> Serving<'a, Scripted, crate::fake::FakeHost, crate::clock::FakeClock> {
    Serving {
        libvirt: &rig.libvirt,
        host: &rig.host,
        clock: &*rig.clock,
        runtime: &rig.runtime_dir,
        state: &rig.state_dir,
        volumes,
        profile: Some(profile),
        expected_uid: UID,
    }
}

pub(super) fn asks() -> FakeWire {
    FakeWire::from_uid(UID).says(&freeze_line())
}

#[test]
fn only_the_user_of_the_socket_is_served() {
    let (rig, volumes) = (rig(1), volumes());
    let profile = [wanted(0, ABORT)];
    for stranger in [FakeWire::from_uid(0), FakeWire::from_uid(UID + 1)] {
        let mut wire = stranger.says(&freeze_line());
        let served = serve(&mut wire, &serving(&rig, &volumes, &profile));
        assert_eq!(served, Served::Refused(Refusal::Peer));
        assert_eq!(wire.written, ["refused peer"]);
        assert!(wire.budgets.is_empty(), "nothing is read from a stranger");
    }
    assert!(rig.libvirt.calls().is_empty());
}

#[test]
fn a_peer_that_cannot_be_told_is_a_stranger() {
    let (rig, volumes) = (rig(1), volumes());
    let profile = [wanted(0, ABORT)];
    let mut wire = FakeWire::unknown_peer().says(&freeze_line());
    let served = serve(&mut wire, &serving(&rig, &volumes, &profile));
    assert_eq!(served, Served::Refused(Refusal::Peer));
    assert!(rig.libvirt.calls().is_empty());
}

#[test]
fn the_line_is_given_the_time_of_the_first_line() {
    let (rig, volumes) = (rig(1), volumes());
    let mut wire = asks();
    serve(&mut wire, &serving(&rig, &volumes, &[]));
    assert_eq!(wire.budgets, [FIRST_LINE_MS]);
}

#[test]
fn a_client_that_goes_before_it_asks_costs_nothing() {
    let (rig, volumes) = (rig(1), volumes());
    let profile = [wanted(0, ABORT)];
    for read in [Ok(Line::Eof), Err(WireError::Io)] {
        let mut wire = FakeWire::from_uid(UID).then(read);
        let served = serve(&mut wire, &serving(&rig, &volumes, &profile));
        assert_eq!(served, Served::Gone);
        assert!(wire.written.is_empty());
    }
    assert!(rig.libvirt.calls().is_empty());
}

#[test]
fn a_line_that_is_slow_long_or_not_text_is_refused_before_anything_is_frozen() {
    let (rig, volumes) = (rig(1), volumes());
    let profile = [wanted(0, ABORT)];
    for error in [WireError::Timeout, WireError::TooLong, WireError::NotText] {
        let mut wire = FakeWire::from_uid(UID).then(Err(error));
        let served = serve(&mut wire, &serving(&rig, &volumes, &profile));
        assert_eq!(served, Served::Refused(Refusal::Command), "{error:?}");
        assert_eq!(wire.written, ["refused command"]);
    }
    assert!(rig.libvirt.calls().is_empty());
    assert!(lock_is_free(&rig));
}

#[test]
fn what_is_not_a_freeze_is_refused() {
    let (rig, volumes) = (rig(1), volumes());
    let profile = [wanted(0, ABORT)];
    for line in ["thaw", "", "freeze", "hello", "freeze x vg0/vms"] {
        let mut wire = FakeWire::from_uid(UID).says(line);
        let served = serve(&mut wire, &serving(&rig, &volumes, &profile));
        assert_eq!(served, Served::Refused(Refusal::Command), "{line:?}");
        assert_eq!(wire.written, ["refused command"]);
    }
    assert!(rig.libvirt.calls().is_empty());
}

#[test]
fn a_client_that_does_not_wait_for_the_answer_is_refused() {
    let (rig, volumes) = (rig(1), volumes());
    let profile = [wanted(0, ABORT)];
    let mut wire = asks();
    wire.pipelined = true;
    let served = serve(&mut wire, &serving(&rig, &volumes, &profile));
    assert_eq!(served, Served::Refused(Refusal::Command));
    assert!(rig.libvirt.calls().is_empty());
    assert!(journal(&rig).is_none());
}

#[test]
fn a_source_that_the_list_does_not_have_is_refused() {
    let rig = rig(1);
    let profile = [wanted(0, ABORT)];
    let other = FakeWire::from_uid(UID).says(&format!("freeze {RUN:016x} vg0/other"));
    let no_path = VolumeList::parse("vg0/vms\n").unwrap();
    for (list, mut wire) in [(volumes(), other), (no_path, asks())] {
        let served = serve(&mut wire, &serving(&rig, &list, &profile));
        assert_eq!(served, Served::Refused(Refusal::Volume));
        assert_eq!(wire.written, ["refused volume"]);
    }
    assert!(rig.libvirt.calls().is_empty());
}

#[test]
fn a_run_that_another_process_holds_is_busy() {
    let (rig, volumes) = (rig(1), volumes());
    let profile = [wanted(0, ABORT)];
    let _held = rig.runtime_dir.lock(&format!("{RUN:016x}.lock")).unwrap();
    let mut wire = asks();
    let served = serve(&mut wire, &serving(&rig, &volumes, &profile));
    assert_eq!(served, Served::Answered);
    assert_eq!(wire.written, ["busy"]);
    assert!(rig.libvirt.calls().is_empty());
}

#[test]
fn a_libvirt_that_does_not_answer_is_unavailable() {
    let (mut rig, volumes) = (rig(1), volumes());
    let profile = [wanted(0, ABORT)];
    rig.libvirt = Scripted {
        inner: FakeHypervisor::absent(Connection::System, Unavailable::NotRunning),
        clock: rig.clock.clone(),
        journal: rig.runtime.path().join("none"),
        freeze_cost: Mutex::new(0),
        thaw_cost: Mutex::new(0),
        freeze_errors: Mutex::default(),
        thaw_errors: Mutex::default(),
        log: Mutex::default(),
        journal_at_freeze: Mutex::default(),
    };
    let mut wire = asks();
    let served = serve(&mut wire, &serving(&rig, &volumes, &profile));
    assert_eq!(served, Served::Answered);
    assert_eq!(wire.written, ["unavailable"]);
}

#[test]
fn a_profile_that_is_not_a_plan_is_refused() {
    let (rig, volumes) = (rig(1), volumes());
    let profile = [wanted(0, ABORT), wanted(0, ABORT)];
    let mut wire = asks();
    let served = serve(&mut wire, &serving(&rig, &volumes, &profile));
    assert_eq!(served, Served::Answered);
    assert_eq!(wire.written, ["refused profile"]);
}

#[test]
fn a_folder_that_cannot_give_the_lock_is_a_refusal_of_the_state() {
    let (rig, volumes) = (rig(1), volumes());
    let profile = [wanted(0, ABORT)];
    fs::remove_dir_all(rig.runtime.path()).unwrap();
    let mut wire = asks();
    let served = serve(&mut wire, &serving(&rig, &volumes, &profile));
    assert_eq!(served, Served::Answered);
    assert_eq!(wire.written, ["refused state"]);
}

#[test]
fn nothing_to_freeze_is_answered_and_leaves_nothing_held() {
    let (rig, volumes) = (rig(1), volumes());
    let mut wire = asks();
    let served = serve(&mut wire, &serving(&rig, &volumes, &[]));
    assert_eq!(served, Served::Answered);
    assert_eq!(wire.written, ["nothing"]);
    assert_eq!(wire.budgets, [FIRST_LINE_MS], "no thaw is waited for");
    assert!(lock_is_free(&rig));
}

#[test]
fn a_run_that_must_stop_says_which_machine_and_why_and_nothing_stays_frozen() {
    let (rig, volumes) = (rig(1), volumes());
    let profile = [wanted(0, ABORT)];
    rig.libvirt
        .fail_freeze(uuid(0), &[HvError::Guest(GuestFault::AgentUnavailable)]);
    let mut wire = asks();
    let served = serve(&mut wire, &serving(&rig, &volumes, &profile));
    assert_eq!(served, Served::Answered);
    assert_eq!(
        wire.written,
        [format!("abort {}:agent_unavailable", uuid(0))]
    );
    assert!(rig.libvirt.inner.frozen().is_empty());
    assert!(lock_is_free(&rig));
}

#[test]
fn the_domain_of_a_machine_is_not_something_the_client_can_name() {
    // The profile is the file of root: a line with a uuid is not a command at all.
    let (rig, volumes) = (rig(1), volumes());
    let mut wire = FakeWire::from_uid(UID).says(&format!("freeze {RUN:016x} vg0/vms {}", uuid(0)));
    let served = serve(&mut wire, &serving(&rig, &volumes, &[wanted(0, ABORT)]));
    assert_eq!(served, Served::Refused(Refusal::Command));
}

#[test]
fn a_profile_that_could_not_be_read_refuses_the_request_and_touches_nothing() {
    let (rig, volumes) = (rig(1), volumes());
    let with = Serving {
        profile: None,
        ..serving(&rig, &volumes, &[])
    };
    let mut wire = asks();
    assert_eq!(serve(&mut wire, &with), Served::Refused(Refusal::Profile));
    assert_eq!(wire.written, ["refused profile"]);
    assert!(rig.libvirt.calls().is_empty());
    assert!(journal(&rig).is_none());
}
