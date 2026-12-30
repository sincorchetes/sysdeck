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

/// A unit that takes `delay` to answer: a probe that hashes a large file.
fn a_slow_unit_at(path: &Path, delay: std::time::Duration) -> JoinHandle<()> {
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
        thread::sleep(delay);
        serve(&connection, Path::new("/proc"), me(), &[]);
    })
}

fn program_of_myself(probe: &Probe) -> bool {
    let pid = getpid().as_raw_nonzero().get() as u32;
    let pidfd = pidfd_open(Pid::from_raw(pid as i32).unwrap(), PidfdFlags::empty()).unwrap();
    probe.program(pid, pidfd.as_fd()).is_ok()
}

/// Longer than the wait of the owners' probe (2 s) and shorter than the one for programs (12 s
/// as installed, more in a build that is not optimized).
const SLOW: std::time::Duration = std::time::Duration::from_secs(3);

#[test]
fn the_probe_of_programs_behind_a_socket_waits_as_long_as_one_that_hashes_files() {
    let folder = TempDir::new("owners-socket");
    let path = folder.path().join("programs.sock");
    let _unit = a_slow_unit_at(&path, SLOW);
    let probe = Probe::start_through_for_programs(Some(&path), &[]);
    assert!(probe.is_through_socket());
    assert!(program_of_myself(&probe));
    assert!(!probe.is_gone());
}

#[test]
fn the_probe_of_owners_behind_a_socket_gives_up_on_a_slow_answer() {
    let folder = TempDir::new("owners-socket");
    let path = folder.path().join("owners.sock");
    let _unit = a_slow_unit_at(&path, SLOW);
    let probe = Probe::connect(&path).unwrap();
    assert!(!program_of_myself(&probe));
    // Given up, and a new probe is asked for behind the same socket (`renew.rs`).
    assert!(!probe.is_gone());
}

#[test]
fn the_probe_of_programs_is_the_child_without_a_socket_and_gone_for_one_that_is_not() {
    let folder = TempDir::new("owners-socket");
    // There is no `sysdeck-owners-probe` next to the test: the child cannot start, and that is said.
    assert!(!Probe::start_through_for_programs(None, &[]).is_through_socket());
    assert!(
        !Probe::start_through_for_programs(Some(&folder.path().join("none")), &[])
            .is_through_socket()
    );
    let not_a_socket = folder.path().join("file");
    std::fs::write(&not_a_socket, b"").unwrap();
    assert!(Probe::start_through_for_programs(Some(&not_a_socket), &[]).is_gone());
}

#[test]
fn only_a_probe_behind_a_socket_is_through_one() {
    let folder = TempDir::new("owners-socket");
    let path = folder.path().join("probe.sock");
    let _unit = a_unit_at(&path, vec![this_program()]);
    assert!(Probe::connect(&path).unwrap().is_through_socket());
    assert!(!Probe::gone().is_through_socket());
    let (ours, _theirs) = crate::channel::pair().unwrap();
    let child = std::process::Command::new("sleep")
        .arg("30")
        .spawn()
        .unwrap();
    assert!(!Probe::over(ours, Some(child)).is_through_socket());
}
