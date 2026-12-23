#![allow(clippy::unwrap_used)]

//! The server over a real unix socket: the user of the connection is the one the kernel says, the line is
//! read from a client that is slow, and nothing is left behind.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use sysdeck_backup_guest_run::{
    FIRST_LINE_MS, FakeHost, Refusal, Served, Serving, SocketWire, StateDir, SystemClock, serve,
};
use sysdeck_backup_snap::VolumeList;
use sysdeck_libvirt::{FakeHypervisor, World};
use sysdeck_machine_spec::Connection;
use sysdeck_testutil::TempDir;

struct Folders {
    runtime: TempDir,
    state: TempDir,
}

fn folders() -> Folders {
    let make = |name| {
        let dir = TempDir::new(name);
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        dir
    };
    Folders {
        runtime: make("serve-socket-run"),
        state: make("serve-socket-state"),
    }
}

/// Serves one connection with no machines in the profile, as the user `uid` is expected.
fn serve_one(server: UnixStream, uid: u32) -> Served {
    let folders = folders();
    let (runtime, state) = (
        StateDir::open(folders.runtime.path()).unwrap(),
        StateDir::open(folders.state.path()).unwrap(),
    );
    let libvirt = FakeHypervisor::new(Connection::System, World::sample(0));
    let volumes = VolumeList::parse("vg0/vms /var/lib/libvirt\n").unwrap();
    let with = Serving {
        libvirt: &libvirt,
        host: &FakeHost::new(),
        clock: &SystemClock::new(),
        runtime: &runtime,
        state: &state,
        volumes: &volumes,
        profile: Some(&[]),
        expected_uid: uid,
    };
    serve(&mut SocketWire::new(server).unwrap(), &with)
}

fn me() -> u32 {
    rustix::process::geteuid().as_raw()
}

fn reply(client: UnixStream) -> String {
    let mut line = String::new();
    BufReader::new(client).read_line(&mut line).unwrap();
    line
}

#[test]
fn a_request_with_nothing_to_freeze_is_answered_over_the_socket() {
    let (server, mut client) = UnixStream::pair().unwrap();
    client
        .write_all(b"freeze 00000000000000ab vg0/vms\n")
        .unwrap();
    assert_eq!(serve_one(server, me()), Served::Answered);
    assert_eq!(reply(client), "nothing\n");
}

#[test]
fn a_user_that_is_not_the_one_of_the_socket_is_turned_away_by_the_kernel_credentials() {
    let (server, mut client) = UnixStream::pair().unwrap();
    client
        .write_all(b"freeze 00000000000000ab vg0/vms\n")
        .unwrap();
    let served = serve_one(server, me() + 1);
    assert_eq!(served, Served::Refused(Refusal::Peer));
    assert_eq!(reply(client), "refused peer\n");
}

#[test]
fn a_client_that_stops_in_the_middle_of_a_sentence_gets_the_time_of_the_first_line_and_no_more() {
    let (server, mut client) = UnixStream::pair().unwrap();
    client.write_all(b"freeze 0000").unwrap();
    let start = Instant::now();
    let served = serve_one(server, me());
    let spent = start.elapsed();
    assert_eq!(served, Served::Refused(Refusal::Command));
    assert!(spent >= Duration::from_millis(FIRST_LINE_MS), "{spent:?}");
    assert!(
        spent < Duration::from_millis(FIRST_LINE_MS + 1_500),
        "{spent:?}"
    );
    assert_eq!(reply(client), "refused command\n");
}
