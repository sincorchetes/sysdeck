//! The real probe program, started as a service starts it, and a service that is confined with
//! Landlock for real: what the unit tests could not say because they ran unconfined.

use std::{
    fs,
    os::{fd::AsFd, unix::fs::PermissionsExt},
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use rustix::process::{Pid, PidfdFlags, pidfd_open};
use sysdeck_confine::{Confined, confine};
use sysdeck_owners::{Denied, Probe, of_process};

const PROBE: &str = env!("CARGO_BIN_EXE_sysdeck-owners-probe");
/// The name that the program of these tests is allowed to have.
const OWNER: &str = "sysdeck";
const IDLE: &str = "SYSDECK_OWNERS_TEST_IDLE";
const IN_THE_CHILD: &str = "SYSDECK_OWNERS_TEST_PIDS";

fn me() -> u32 {
    rustix::process::getuid().as_raw()
}

/// A folder of ours, removed when the test is over.
struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("sysdeck-owners-it-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
        Self(folder)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A child that is killed and waited for when the test ends.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A program that runs under the name that is an owner, in a file and a folder that only this
/// user writes (the user standing in for root): the probe itself, which waits for its input.
fn an_owner(scratch: &Scratch) -> (Running, u32) {
    let file = scratch.0.join(OWNER);
    fs::copy(std::env::current_exe().unwrap(), &file).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    // Another test may fork while the copy is still open for writing: "text file busy".
    let child = (0..50)
        .find_map(|_| {
            let started = Command::new(&file)
                .args(["idle_as_an_owner", "--exact", "--include-ignored"])
                .env(IDLE, "1")
                .stdout(Stdio::null())
                .spawn();
            started.ok().or_else(|| {
                std::thread::sleep(Duration::from_millis(20));
                None
            })
        })
        .expect("the owner program starts");
    let pid = child.id();
    (Running(child), pid)
}

/// What the program that is an owner does: nothing, for a minute. The probe program is not used
/// for this because it makes itself non-dumpable, and a process that is not dumpable has no
/// readable `/proc/<pid>/exe` for the others.
#[test]
#[ignore = "only run as the owner of the other tests"]
fn idle_as_an_owner() {
    if std::env::var_os(IDLE).is_some() {
        std::thread::sleep(Duration::from_secs(60));
    }
}

fn another() -> (Running, u32) {
    let child = Command::new("sleep").arg("60").spawn().unwrap();
    let pid = child.id();
    (Running(child), pid)
}

fn identify(probe: &Probe, pid: u32) -> Result<(), Denied> {
    let pidfd = pidfd_open(Pid::from_raw(pid as i32).unwrap(), PidfdFlags::empty()).unwrap();
    probe.identify(pid, pidfd.as_fd())
}

#[test]
fn the_probe_program_tells_an_owner_from_any_other_program() {
    let scratch = Scratch::new("tells");
    let (_owner, owner) = an_owner(&scratch);
    let (_other, other) = another();
    let probe = Probe::spawn(PROBE.as_ref(), me(), &[OWNER]).unwrap();
    assert_eq!(identify(&probe, owner), Ok(()));
    assert!(matches!(identify(&probe, other), Err(Denied::NotOwner(path)) if !path.is_empty()));
    assert_eq!(identify(&probe, owner), Ok(()));
}

#[test]
fn the_probe_program_ends_by_itself_when_its_channel_is_closed() {
    let (ours, theirs) = {
        let probe = Probe::spawn(PROBE.as_ref(), me(), &[OWNER]).unwrap();
        // The probe is a child of ours; ending it is closing the channel, which dropping does.
        drop(probe);
        return_pair()
    };
    drop(ours);
    let mut child = Command::new(PROBE)
        .args([&me().to_string(), OWNER])
        .stdin(Stdio::from(theirs))
        .spawn()
        .unwrap();
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        assert!(started.elapsed() < Duration::from_secs(5), "it did not end");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(status.success(), "{status}");
}

/// The two ends of a channel, for a test that closes one of them.
fn return_pair() -> (std::os::fd::OwnedFd, std::os::fd::OwnedFd) {
    let (a, b) = std::os::unix::net::UnixStream::pair().unwrap();
    (a.into(), b.into())
}

#[test]
fn a_probe_started_wrongly_says_so_and_ends() {
    for args in [&[][..], &["x"], &["0"], &["0", "a/b"]] {
        let status = Command::new(PROBE)
            .args(args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(!status.success(), "{args:?}");
    }
}

#[test]
fn a_probe_with_a_input_that_is_not_a_channel_ends() {
    let status = Command::new(PROBE)
        .args(["0", OWNER])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(!status.success());
}

/// What the confined child does: the probe is started first, as a service starts it, and then
/// the child confines itself for good. It reads the pids it is to tell from its environment.
fn confined_child(owner: u32, other: u32) {
    let probe = Probe::spawn(PROBE.as_ref(), me(), &[OWNER]).unwrap();
    match confine(None) {
        Ok(Confined::Not) => return println!("SKIPPED"),
        Ok(_) => {}
        Err(error) => panic!("{error}"),
    }
    // What a confined process cannot do itself: read the link of a program outside its domain.
    let proc = std::path::Path::new("/proc");
    assert_eq!(
        of_process(proc, owner, me(), &[OWNER]),
        Err(Denied::Unknown),
        "Landlock should keep a confined process from reading /proc/<pid>/exe of the others"
    );
    // What the probe, which is outside the domain, tells for it.
    assert_eq!(identify(&probe, owner), Ok(()));
    assert!(matches!(identify(&probe, other), Err(Denied::NotOwner(_))));
    println!("CONFINED");
}

#[test]
fn a_confined_service_tells_the_programs_apart_through_the_probe() {
    if let Ok(pids) = std::env::var(IN_THE_CHILD) {
        let (owner, other) = pids.split_once(' ').unwrap();
        return confined_child(owner.parse().unwrap(), other.parse().unwrap());
    }
    let scratch = Scratch::new("confined");
    let (_owner, owner) = an_owner(&scratch);
    let (_other, other) = another();
    let out = Command::new(std::env::current_exe().unwrap())
        .args([
            "a_confined_service_tells_the_programs_apart_through_the_probe",
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(IN_THE_CHILD, format!("{owner} {other}"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        said.contains("CONFINED") || said.contains("SKIPPED"),
        "{said}"
    );
}

/// This test program's own file name, which is the client when the probe is told so.
fn this_program() -> String {
    let exe = std::env::current_exe().unwrap();
    exe.file_name().unwrap().to_str().unwrap().to_owned()
}

/// The probe program as the unit of a user manager starts it for one client: with the socket as
/// its input, whose other end is this process. Gives the channel and the child.
fn probe_for(client: &str, owner: &str) -> (Probe, Running) {
    let (ours, theirs) = sysdeck_owners::channel::pair().unwrap();
    sysdeck_owners::channel::bound_the_wait(&ours, Duration::from_secs(2)).unwrap();
    let child = Command::new(PROBE)
        .args(["--client", client, &me().to_string(), owner])
        .stdin(Stdio::from(theirs))
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    (Probe::over(ours, None), Running(child))
}

#[test]
fn the_probe_of_a_unit_serves_the_program_it_works_for() {
    let scratch = Scratch::new("client");
    let (_owner, owner) = an_owner(&scratch);
    let (probe, mut child) = probe_for(&this_program(), OWNER);
    assert_eq!(identify(&probe, owner), Ok(()));
    assert!(child.0.try_wait().unwrap().is_none(), "it is still serving");
}

#[test]
fn the_probe_of_a_unit_closes_on_a_program_that_is_not_its_client() {
    let scratch = Scratch::new("stranger");
    let (_owner, owner) = an_owner(&scratch);
    let (probe, mut child) = probe_for("sysdeck-clipboardd", OWNER);
    assert_eq!(identify(&probe, owner), Err(Denied::Unknown));
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            break status;
        }
        assert!(started.elapsed() < Duration::from_secs(5), "it did not end");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(!status.success(), "{status}");
}

#[test]
fn a_client_that_is_not_a_name_is_refused_at_the_start() {
    let status = Command::new(PROBE)
        .args(["--client", "a/b", "0"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(!status.success());
}
