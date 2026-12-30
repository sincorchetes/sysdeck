use std::io::Read;
use std::os::fd::AsRawFd;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::*;

#[test]
fn the_flags_of_a_descriptor_are_read_in_octal_from_its_line() {
    let info = "pos:\t0\nflags:\t02000002\nmnt_id:\t17\n";
    assert_eq!(flags(info), Some(0o2_000_002));
    assert_eq!(flags("flags:\t0\n"), Some(0));
    assert_eq!(flags("pos:\t0\n"), None);
    assert_eq!(flags("flags:\tzz\n"), None);
    assert_eq!(flags(""), None);
}

#[test]
fn a_descriptor_that_would_cross_an_exec_is_a_leak_and_one_that_would_not_is_not() {
    let closed_on_exec = std::fs::File::open("/dev/null").unwrap();
    let kept = rustix::io::dup(&closed_on_exec).unwrap();
    let found = leaks().unwrap();
    let number = |fd: i32| u32::try_from(fd).unwrap();
    assert!(found.contains(&number(kept.as_raw_fd())), "{found:?}");
    assert!(
        !found.contains(&number(closed_on_exec.as_raw_fd())),
        "{found:?}"
    );
    assert!(found.iter().all(|fd| *fd > 2), "the console is not a leak");
    assert!(found.windows(2).all(|pair| pair[0] < pair[1]), "in order");
}

/// A client is started with its end of the socket open to every program that is started at that moment, which
/// is nothing in the kiosk (one thread) and the other tests of this file here: they take turns.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn alone() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

const PROBE: &str = "child::tests::the_client_probe";
/// What the probe ends with when the client was started as it should be.
const STARTED_WELL: i32 = 42;

/// Run by `the_client_gets_one_socket_and_nothing_else` as the client: it looks at what it was given.
/// By itself, in a normal run of the tests, it has nothing to look at and passes.
#[test]
fn the_client_probe() {
    let Some(number) = std::env::var_os("WAYLAND_SOCKET") else {
        return;
    };
    let target = std::fs::read_link(format!("/proc/self/fd/{}", number.to_str().unwrap())).unwrap();
    assert!(
        target.to_str().unwrap().starts_with("socket:"),
        "{target:?}"
    );
    assert!(std::env::var_os("WAYLAND_DISPLAY").is_none());
    let mut sockets = Vec::new();
    for entry in std::fs::read_dir("/proc/self/fd").unwrap() {
        let path = entry.unwrap().path();
        let fd: u32 = path.file_name().unwrap().to_str().unwrap().parse().unwrap();
        let is_socket = std::fs::read_link(&path)
            .is_ok_and(|target| target.to_str().is_some_and(|t| t.starts_with("socket:")));
        if fd > 2 && is_socket {
            sockets.push(path.clone());
        }
    }
    assert_eq!(
        sockets.len(),
        1,
        "the socket of the client and no other: {sockets:?}"
    );
    std::process::exit(STARTED_WELL);
}

fn exit_of(client: &mut Client) -> ExitStatus {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(status) = client.exited().unwrap() {
            return status;
        }
        assert!(Instant::now() < end, "the client never ended");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn the_client_gets_one_socket_and_nothing_else_and_the_kiosk_keeps_the_other_end() {
    let _turn = alone();
    let this = std::env::current_exe().unwrap();
    let args: Vec<OsString> = ["--exact", PROBE, "--nocapture"]
        .into_iter()
        .map(OsString::from)
        .collect();
    let (mut client, mut ours) = spawn(this.as_os_str(), &args).unwrap();
    let status = exit_of(&mut client);
    assert_eq!(status.code(), Some(STARTED_WELL), "{status:?}");
    // The client is gone and the kiosk's copy of its end was closed: this end says so.
    ours.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    let mut left = Vec::new();
    assert_eq!(ours.read_to_end(&mut left).unwrap(), 0);
}

#[test]
fn a_client_that_is_running_is_not_ended_until_it_is_told_and_is_then_taken() {
    let _turn = alone();
    let (mut client, _ours) = spawn(OsStr::new("sleep"), &[OsString::from("60")]).unwrap();
    assert!(client.exited().unwrap().is_none());
    let status = client.stop().unwrap();
    assert!(!status.success());
}

#[test]
fn a_client_that_is_let_go_without_being_stopped_is_ended_and_taken() {
    let _turn = alone();
    let (client, _ours) = spawn(OsStr::new("sleep"), &[OsString::from("60")]).unwrap();
    let process = std::path::PathBuf::from(format!("/proc/{}", client.child.id()));
    assert!(process.exists());
    drop(client);
    // Taken, not a zombie: nothing is left of it under /proc.
    assert!(!process.exists(), "{process:?}");
}

#[test]
fn a_client_that_ended_by_itself_is_left_as_it_ended_when_it_is_let_go() {
    let _turn = alone();
    let (mut client, _ours) = spawn(OsStr::new("true"), &[]).unwrap();
    assert!(exit_of(&mut client).success());
    drop(client);
}

#[test]
fn a_program_that_is_not_there_is_an_error() {
    let _turn = alone();
    let error = spawn(OsStr::new("/nonexistent/greeter"), &[])
        .err()
        .unwrap();
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
}
