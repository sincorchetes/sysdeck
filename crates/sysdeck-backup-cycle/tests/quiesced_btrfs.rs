#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! A whole run on a Btrfs subvolume with guests to freeze: the cycle, the classes of Btrfs behind real
//! sockets with a Btrfs in memory, and a unit that says what it is told to.

mod btrfs_machine;
mod common;

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::thread::{self, JoinHandle};

use btrfs_machine::{FS, Machine, on_subvolume};
use sysdeck_backup_cycle::succeeded;
use sysdeck_backup_guest::{DiskPin, OnAgentFailure, Wanted, render_profile};
use sysdeck_libvirt::{DomainUuid, sample_uuid};

fn machine() -> Machine {
    let machine = Machine::new(&format!("btrfs:{FS}/@home /home\n"));
    let profile = render_profile(&[Wanted {
        uuid: DomainUuid::parse(&sample_uuid(0)).unwrap(),
        pin: DiskPin::from_bytes([1; 32]),
        on_agent_failure: OnAgentFailure::Abort,
        accept_inconsistent: false,
    }]);
    std::fs::write(&machine.paths.guests, profile).unwrap();
    machine
}

/// A unit that answers one connection: `ready` and then `last` once it hears `thaw`.
fn unit(machine: &Machine, ready: &'static str, last: &'static str) -> JoinHandle<Vec<String>> {
    let listener = UnixListener::bind(&machine.paths.guest_socket).unwrap();
    thread::spawn(move || {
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

fn snapshots(machine: &Machine) -> usize {
    machine.btrfs.lock().unwrap().snapshots().len()
}

#[test]
fn a_run_on_a_subvolume_freezes_the_guests_for_the_snapshot_thaws_them_and_goes_on() {
    let machine = machine();
    let unit = unit(&machine, "ready 1\n", "thawed\n");
    let (ran, said) = machine.run(&on_subvolume(), 0xab);
    assert!(succeeded(&ran), "{said}");
    assert_eq!(
        unit.join().unwrap(),
        [
            format!("freeze 00000000000000ab btrfs:{FS}/@home"),
            "thaw".to_owned()
        ]
    );
    assert_eq!(snapshots(&machine), 0, "given back");
}

#[test]
fn a_thaw_that_came_before_it_was_asked_fails_the_run_and_the_snapshot_is_destroyed() {
    let machine = machine();
    let unit = unit(&machine, "ready 1\n", "deadline\n");
    let (ran, said) = machine.run(&on_subvolume(), 0xab);
    assert!(said.starts_with("OK run="), "{said}");
    assert!(!succeeded(&ran), "{said}");
    unit.join().unwrap();
    assert_eq!(snapshots(&machine), 0);
    assert!(machine.btrfs.lock().unwrap().mounts().is_empty());
}

#[test]
fn an_answer_that_stops_the_run_leaves_btrfs_alone() {
    for reply in ["unavailable\n", "busy\n", "refused profile\n", "abort\n"] {
        let machine = machine();
        let unit = unit(&machine, reply, "");
        let (ran, _) = machine.run(&on_subvolume(), 0xab);
        assert!(!succeeded(&ran), "{reply:?}");
        unit.join().unwrap();
        assert_eq!(snapshots(&machine), 0, "{reply:?}");
    }
}

#[test]
fn guests_to_freeze_and_no_unit_is_a_run_that_makes_no_snapshot() {
    let machine = machine();
    let (ran, said) = machine.run(&on_subvolume(), 0xab);
    assert!(!succeeded(&ran), "{said}");
    assert_eq!(snapshots(&machine), 0);
}

#[test]
fn a_profile_that_cannot_be_read_is_a_run_that_does_not_begin_and_mounts_nothing() {
    let machine = machine();
    std::fs::write(&machine.paths.guests, "garbage\n").unwrap();
    let (ran, said) = machine.run(&on_subvolume(), 0xab);
    assert_eq!((said.as_str(), succeeded(&ran)), ("ERR failed\n", false));
    let log = machine.btrfs.lock().unwrap().log.clone();
    assert!(
        log.is_empty(),
        "the classes were not asked anything: {log:?}"
    );
}
