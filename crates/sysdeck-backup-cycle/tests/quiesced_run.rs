#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! A whole run on a logical volume with guests to freeze: the cycle, the classes of LVM behind real
//! sockets, and a unit that says what it is told to.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::thread::JoinHandle;

use common::*;
use sysdeck_backup_cycle::{Trial, run_cycle, succeeded};
use sysdeck_backup_guest::{DiskPin, OnAgentFailure, Wanted, render_profile};
use sysdeck_backup_snap::{RunId, Step};
use sysdeck_backup_wire::CycleRequest;
use sysdeck_libvirt::{DomainUuid, sample_uuid};

fn profile() -> String {
    render_profile(&[Wanted {
        uuid: DomainUuid::parse(&sample_uuid(0)).unwrap(),
        pin: DiskPin::from_bytes([1; 32]),
        on_agent_failure: OnAgentFailure::Abort,
        accept_inconsistent: false,
    }])
}

/// A unit that answers one connection: `ready` and then `last` once it hears `thaw`. What it heard is
/// given back.
fn unit(world: &World, ready: &'static str, last: &'static str) -> JoinHandle<Vec<String>> {
    let listener = UnixListener::bind(&world.paths.guest_socket).unwrap();
    std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let (mut out, mut reader) = (stream.try_clone().unwrap(), BufReader::new(stream));
        let mut heard = Vec::new();
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        heard.push(line.trim_end().to_owned());
        out.write_all(ready.as_bytes()).unwrap();
        if ready.starts_with("ready") {
            line.clear();
            reader.read_line(&mut line).unwrap();
            heard.push(line.trim_end().to_owned());
            out.write_all(last.as_bytes()).unwrap();
        }
        heard
    })
}

fn run(world: &World) -> (Option<sysdeck_backup_cycle::Ran>, String) {
    let mut out = Vec::new();
    let request = CycleRequest::lvm(&name("vg0"), &name("data"));
    let ran = run_cycle(
        &world.paths,
        &request,
        RunId::new(0xab),
        NOW,
        &mut out,
        &mut Trial,
    );
    (ran, String::from_utf8(out).unwrap())
}

fn made_a_snapshot(world: &World) -> bool {
    world.fake.lock().unwrap().calls.contains(&Step::Create)
}

#[test]
fn a_run_with_guests_freezes_them_for_the_snapshot_and_thaws_them_and_goes_on() {
    let world = World::new("vg0/data\n");
    std::fs::write(&world.paths.guests, profile()).unwrap();
    let unit = unit(&world, "ready 1\n", "thawed\n");
    let (ran, said) = run(&world);
    assert_eq!(said, "OK run=00000000000000ab\nEND state=done copied=0\n");
    assert!(succeeded(&ran));
    assert_eq!(
        unit.join().unwrap(),
        ["freeze 00000000000000ab vg0/data", "thaw"]
    );
    assert!(made_a_snapshot(&world));
    assert_eq!(world.leftovers(), (vec![], vec![]));
}

#[test]
fn a_thaw_that_came_before_it_was_asked_fails_the_run_and_leaves_no_snapshot() {
    let world = World::new("vg0/data\n");
    std::fs::write(&world.paths.guests, profile()).unwrap();
    let unit = unit(&world, "ready 1\n", "deadline\n");
    let (ran, said) = run(&world);
    assert!(said.starts_with("OK run="), "{said}");
    assert!(!succeeded(&ran), "{said}");
    unit.join().unwrap();
    assert!(made_a_snapshot(&world), "it was made, and then taken away");
    assert_eq!(world.leftovers(), (vec![], vec![]));
    assert_eq!(world.state_files(), Vec::<String>::new());
}

#[test]
fn an_answer_that_stops_the_run_leaves_lvm_alone() {
    for reply in ["unavailable\n", "busy\n", "refused profile\n", "abort\n"] {
        let world = World::new("vg0/data\n");
        std::fs::write(&world.paths.guests, profile()).unwrap();
        let unit = unit(&world, reply, "");
        let (ran, _) = run(&world);
        assert!(!succeeded(&ran), "{reply:?}");
        unit.join().unwrap();
        assert!(!made_a_snapshot(&world), "{reply:?}");
        assert_eq!(world.leftovers(), (vec![], vec![]));
    }
}

#[test]
fn guests_to_freeze_and_no_unit_is_a_run_that_makes_no_snapshot() {
    let world = World::new("vg0/data\n");
    std::fs::write(&world.paths.guests, profile()).unwrap();
    let (ran, said) = run(&world);
    assert!(!succeeded(&ran), "{said}");
    assert!(!made_a_snapshot(&world));
    assert_eq!(world.state_files(), Vec::<String>::new());
}

#[test]
fn a_profile_that_cannot_be_read_is_a_run_that_does_not_begin() {
    let world = World::new("vg0/data\n");
    std::fs::write(&world.paths.guests, "garbage\n").unwrap();
    let (ran, said) = run(&world);
    assert_eq!((said.as_str(), succeeded(&ran)), ("ERR failed\n", false));
    assert_eq!(world.calls(), 0, "no class was called");
    assert_eq!(world.state_files(), Vec::<String>::new());
}

#[test]
fn a_profile_with_no_machine_does_not_ask_the_unit_for_anything() {
    let world = World::new("vg0/data\n");
    std::fs::write(&world.paths.guests, "# no machine\n").unwrap();
    let (ran, said) = run(&world);
    assert!(succeeded(&ran), "{said}");
}
