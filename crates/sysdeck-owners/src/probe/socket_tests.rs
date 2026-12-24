//! The probe behind the socket of a unit: a listener of the test stands in for the unit and serves
//! each connection as the probe program does.

use std::{
    ffi::OsString,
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

use super::{Probe, socket_in};
use crate::{Denied, serve::serve};

fn me() -> u32 {
    rustix::process::getuid().as_raw()
}

fn this_program() -> String {
    let exe = std::env::current_exe().unwrap();
    exe.file_name().unwrap().to_str().unwrap().to_owned()
}

/// A socket at `path` that serves one connection for `names`, as a unit with `Accept=yes` does.
fn a_unit_at(path: &Path, names: Vec<String>) -> JoinHandle<()> {
    let listener = socket_with(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )
    .unwrap();
    bind(&listener, &SocketAddrUnix::new(path).unwrap()).unwrap();
    listen(&listener, 1).unwrap();
    thread::spawn(move || {
        let connection: OwnedFd = accept(&listener).unwrap();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        serve(&connection, Path::new("/proc"), me(), &names);
    })
}

fn identify_myself(probe: &Probe) -> Result<(), Denied> {
    let pid = getpid().as_raw_nonzero().get() as u32;
    let pidfd = pidfd_open(Pid::from_raw(pid as i32).unwrap(), PidfdFlags::empty()).unwrap();
    probe.identify(pid, pidfd.as_fd())
}

#[test]
fn a_probe_behind_a_socket_tells_what_it_is_asked() {
    let folder = TempDir::new("owners-socket");
    let path = folder.path().join("probe.sock");
    let _unit = a_unit_at(&path, vec![this_program()]);
    let probe = Probe::connect(&path).unwrap();
    assert_eq!(identify_myself(&probe), Ok(()));
    assert_eq!(identify_myself(&probe), Ok(()));
}

#[test]
fn a_probe_behind_a_socket_refuses_a_program_that_is_not_an_owner() {
    let folder = TempDir::new("owners-socket");
    let path = folder.path().join("probe.sock");
    let _unit = a_unit_at(&path, vec!["sysdeck".into()]);
    let probe = Probe::connect(&path).unwrap();
    assert!(matches!(identify_myself(&probe), Err(Denied::NotOwner(_))));
}

#[test]
fn nothing_at_the_socket_is_an_error_and_nothing_is_made() {
    let folder = TempDir::new("owners-socket");
    let path = folder.path().join("missing.sock");
    assert!(Probe::connect(&path).is_err());
    assert!(!path.exists());
}

#[test]
fn a_socket_that_is_there_is_used_and_one_that_does_not_answer_is_a_probe_that_is_gone() {
    let folder = TempDir::new("owners-socket");
    let path = folder.path().join("probe.sock");
    let _unit = a_unit_at(&path, vec![this_program()]);
    let used = Probe::start_through(Some(&path), me(), &["x"]);
    assert!(!used.is_gone());
    assert_eq!(identify_myself(&used), Ok(()));

    let not_a_socket = folder.path().join("file");
    std::fs::write(&not_a_socket, b"").unwrap();
    assert!(Probe::start_through(Some(&not_a_socket), me(), &["x"]).is_gone());
}

#[test]
fn the_socket_of_a_service_is_in_its_own_folder_of_the_runtime_one() {
    assert_eq!(
        socket_in(Some(OsString::from("/run/user/1000")), "clipboardd"),
        Some("/run/user/1000/sysdeck-owners/clipboardd.sock".into())
    );
}

#[test]
fn there_is_no_socket_without_an_absolute_runtime_folder() {
    assert_eq!(socket_in(None, "clipboardd"), None);
    assert_eq!(
        socket_in(Some(OsString::from("run/user")), "clipboardd"),
        None
    );
    assert_eq!(socket_in(Some(OsString::new()), "clipboardd"), None);
}
