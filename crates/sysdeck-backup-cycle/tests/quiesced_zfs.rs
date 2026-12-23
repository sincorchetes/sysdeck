#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! A whole run on a ZFS dataset with guests to freeze: the cycle, the classes of ZFS behind real
//! sockets with a ZFS in memory, and a unit that says what it is told to.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use common::NOW;
use sysdeck_backup_cycle::{Paths, Trial, run_cycle, succeeded};
use sysdeck_backup_guest::{DiskPin, OnAgentFailure, Wanted, render_profile};
use sysdeck_backup_snap::{RunId, Source, ZfsName};
use sysdeck_backup_wire::{Class, CycleRequest, serve_zfs};
use sysdeck_backup_zfs::{CanMount, FakeZfs, Inspection};
use sysdeck_libvirt::{DomainUuid, sample_uuid};
use sysdeck_testutil::TempDir;

fn dataset() -> ZfsName {
    ZfsName::new("tank/home").unwrap()
}

struct Machine {
    _dir: TempDir,
    paths: Paths,
    zfs: Arc<Mutex<FakeZfs>>,
}

fn machine() -> Machine {
    let dir = TempDir::new("cqz");
    let at = |p: &str| dir.path().join(p);
    let paths = Paths {
        state_dir: at("state"),
        mount_root: at("mnt"),
        snapshot_socket: at("snapshot.sock"),
        mount_socket: at("mount.sock"),
        zfs_snapshot_socket: at("zfs-snapshot.sock"),
        zfs_mount_socket: at("zfs-mount.sock"),
        btrfs_snapshot_socket: at("btrfs-snapshot.sock"),
        btrfs_mount_socket: at("btrfs-mount.sock"),
        cycle_socket: at("cycle.sock"),
        history: at("history"),
        volumes: at("volumes"),
        guests: at("guests"),
        guest_socket: at("guest.sock"),
    };
    for folder in [&paths.state_dir, &paths.mount_root, &paths.history] {
        std::fs::create_dir(folder).unwrap();
    }
    std::fs::write(&paths.volumes, "zfs:tank/home\n").unwrap();
    std::fs::write(&paths.guests, profile()).unwrap();
    let inspection = Inspection {
        filesystem: true,
        guid: 4242,
        available: 10 << 30,
        canmount: CanMount::On,
        encrypted: false,
        key_loaded: false,
    };
    let zfs = Arc::new(Mutex::new(
        FakeZfs::new().with_dataset(&dataset(), inspection),
    ));
    for (path, class) in [
        (&paths.zfs_snapshot_socket, Class::ZfsSnapshot),
        (&paths.zfs_mount_socket, Class::ZfsMount),
    ] {
        let listener = UnixListener::bind(path).unwrap();
        let zfs = Arc::clone(&zfs);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut zfs = zfs.lock().unwrap();
                let _ = serve_zfs(class, &stream, &stream, &mut *zfs);
            }
        });
    }
    Machine {
        _dir: dir,
        paths,
        zfs,
    }
}

fn profile() -> String {
    render_profile(&[Wanted {
        uuid: DomainUuid::parse(&sample_uuid(0)).unwrap(),
        pin: DiskPin::from_bytes([1; 32]),
        on_agent_failure: OnAgentFailure::Abort,
        accept_inconsistent: false,
    }])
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

fn run(machine: &Machine) -> (Option<sysdeck_backup_cycle::Ran>, String) {
    let mut out = Vec::new();
    let request = CycleRequest {
        source: Source::Zfs(dataset()),
    };
    let ran = run_cycle(
        &machine.paths,
        &request,
        RunId::new(0xab),
        NOW,
        &mut out,
        &mut Trial,
    );
    (ran, String::from_utf8(out).unwrap())
}

fn snapshots(machine: &Machine) -> usize {
    machine.zfs.lock().unwrap().snapshots().len()
}

#[test]
fn a_run_on_a_dataset_freezes_the_guests_for_the_snapshot_thaws_them_and_goes_on() {
    let machine = machine();
    let unit = unit(&machine, "ready 1\n", "thawed\n");
    let (ran, said) = run(&machine);
    assert!(succeeded(&ran), "{said}");
    assert_eq!(
        unit.join().unwrap(),
        ["freeze 00000000000000ab zfs:tank/home", "thaw"]
    );
    assert_eq!(snapshots(&machine), 0, "given back");
}

#[test]
fn a_thaw_that_came_before_it_was_asked_fails_the_run_and_the_snapshot_is_destroyed() {
    let machine = machine();
    let unit = unit(&machine, "ready 1\n", "deadline\n");
    let (ran, said) = run(&machine);
    assert!(said.starts_with("OK run="), "{said}");
    assert!(!succeeded(&ran), "{said}");
    unit.join().unwrap();
    assert_eq!(snapshots(&machine), 0);
    assert!(machine.zfs.lock().unwrap().mounts().is_empty());
}

#[test]
fn an_answer_that_stops_the_run_leaves_zfs_alone() {
    for reply in ["unavailable\n", "busy\n", "refused profile\n", "abort\n"] {
        let machine = machine();
        let unit = unit(&machine, reply, "");
        let (ran, _) = run(&machine);
        assert!(!succeeded(&ran), "{reply:?}");
        unit.join().unwrap();
        assert_eq!(snapshots(&machine), 0, "{reply:?}");
    }
}

#[test]
fn guests_to_freeze_and_no_unit_is_a_run_that_makes_no_snapshot() {
    let machine = machine();
    let (ran, said) = run(&machine);
    assert!(!succeeded(&ran), "{said}");
    assert_eq!(snapshots(&machine), 0);
}

#[test]
fn a_profile_that_cannot_be_read_is_a_run_that_does_not_begin() {
    let machine = machine();
    std::fs::write(&machine.paths.guests, "garbage\n").unwrap();
    let (ran, said) = run(&machine);
    assert_eq!((said.as_str(), succeeded(&ran)), ("ERR failed\n", false));
}
