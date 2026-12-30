//! A probe that stops answering is asked of again, a few times and then never more.

use std::{
    os::fd::{AsFd, OwnedFd},
    path::Path,
    thread::{self, JoinHandle},
};

use rustix::{
    net::{
        AddressFamily, SocketAddrUnix, SocketFlags, SocketType, accept, bind, listen, socket_with,
    },
    process::{Pid, PidfdFlags, getpid, pidfd_open},
};
use sysdeck_testutil::TempDir;

use super::MOST_RENEWALS;
use crate::{Denied, probe::Probe, serve::serve};

fn this_program() -> String {
    let exe = std::env::current_exe().unwrap();
    exe.file_name().unwrap().to_str().unwrap().to_owned()
}

/// A unit at `path` that takes one connection for each probe, as `Accept=yes` does: the first
/// `broken` are closed with nothing said, as a probe that died, and the rest are served.
fn a_unit_at(path: &Path, broken: usize, served: usize) -> JoinHandle<()> {
    let listener = socket_with(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )
    .unwrap();
    bind(&listener, &SocketAddrUnix::new(path).unwrap()).unwrap();
    listen(&listener, 8).unwrap();
    let names = vec![this_program()];
    thread::spawn(move || {
        for at in 0..broken.saturating_add(served) {
            let connection: OwnedFd = accept(&listener).unwrap();
            if at < broken {
                drop(connection);
                continue;
            }
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            let me = rustix::process::getuid().as_raw();
            serve(&connection, Path::new("/proc"), me, &names);
        }
    })
}

fn identify_myself(probe: &Probe) -> Result<(), Denied> {
    let pid = getpid().as_raw_nonzero().get() as u32;
    let pidfd = pidfd_open(Pid::from_raw(pid as i32).unwrap(), PidfdFlags::empty()).unwrap();
    probe.identify(pid, pidfd.as_fd())
}

#[test]
fn a_probe_that_stops_answering_is_followed_by_a_new_one() {
    let folder = TempDir::new("owners-renew");
    let path = folder.path().join("probe.sock");
    let _unit = a_unit_at(&path, 1, 1);
    let probe = Probe::connect(&path).unwrap();
    // The first probe is gone: this caller is refused, and a new probe is asked for.
    assert_eq!(identify_myself(&probe), Err(Denied::Unknown));
    assert!(!probe.is_gone());
    assert_eq!(identify_myself(&probe), Ok(()));
}

#[test]
fn after_the_most_new_probes_the_probe_is_gone_for_good() {
    let folder = TempDir::new("owners-renew");
    let path = folder.path().join("probe.sock");
    let _unit = a_unit_at(&path, MOST_RENEWALS + 1, 0);
    let probe = Probe::connect(&path).unwrap();
    for _ in 0..MOST_RENEWALS {
        assert_eq!(identify_myself(&probe), Err(Denied::Unknown));
        assert!(!probe.is_gone(), "a new one was asked for");
    }
    assert_eq!(identify_myself(&probe), Err(Denied::Unknown));
    assert!(probe.is_gone());
    assert_eq!(identify_myself(&probe), Err(Denied::Unknown));
}

#[test]
fn a_probe_that_is_not_behind_a_socket_is_not_asked_of_again() {
    let (ours, theirs) = crate::channel::pair().unwrap();
    drop(theirs);
    let probe = Probe::over(ours, None);
    assert_eq!(identify_myself(&probe), Err(Denied::Unknown));
    assert!(probe.is_gone());
}
