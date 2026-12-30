//! The door with real processes: this test program run again as an owner that knocks, as one that
//! makes its memory private, and as the attacker of N-01, which connects, gives its socket to an
//! accomplice and becomes the installed program with `exec`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod rig;

use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    os::{
        fd::OwnedFd,
        unix::{net::UnixStream, process::CommandExt},
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use rig::{Door, Running, probe, probe_after_exec, stand_in, this_program};
use sysdeck_owners::{
    channel,
    door::{self, Refused, Role},
};

const MODE: &str = "SYSDECK_DOOR_TEST_MODE";
const DOOR: &str = "SYSDECK_DOOR_TEST_PATH";
const STAND_IN: &str = "SYSDECK_DOOR_TEST_STAND_IN";
const LOADER: [&str; 3] = ["LD_PRELOAD", "LD_AUDIT", "LD_LIBRARY_PATH"];

/// What this program does when it is run again by a test; run by itself it does nothing.
#[test]
fn the_child() {
    let Some(mode) = std::env::var_os(MODE) else {
        return;
    };
    let path = PathBuf::from(std::env::var_os(DOOR).unwrap());
    match mode.to_str().unwrap() {
        "honest" => hold(door::knock(&path, Role::Owner, || {})),
        "private" => hold(door::knock(&path, Role::Owner, || {
            rustix::process::set_dumpable_behavior(rustix::process::DumpableBehavior::NotDumpable)
                .unwrap();
        })),
        "attacker" => attack(&path),
        "accomplice" => accomplice(),
        _ => panic!("no such mode"),
    }
}

/// Holds the connection that came in; one that was not let in ends, which the test sees.
fn hold(knocked: std::io::Result<UnixStream>) {
    if let Ok(_stream) = knocked {
        thread::sleep(Duration::from_secs(30));
    }
}

/// N-01 at the door: the attacker says HELLO as itself, gives the socket to an accomplice that
/// answers the challenge, and becomes the installed program, keeping its pid.
fn attack(path: &Path) {
    let mut stream = UnixStream::connect(path).unwrap();
    let mut ready = [0u8; 1];
    stream.read_exact(&mut ready).unwrap();
    let kept = stream.try_clone().unwrap();
    // Not waited for: this process becomes the stand-in, and the accomplice ends when the door
    // closes the socket.
    #[allow(clippy::zombie_processes)]
    rerun("accomplice", path)
        .stdin(Stdio::from(OwnedFd::from(kept)))
        .spawn()
        .unwrap();
    stream.write_all(b"SDKD1\0\x01\0").unwrap();
    let error = Command::new(std::env::var_os(STAND_IN).unwrap())
        .arg0("sleep")
        .arg("30")
        .env_clear()
        .exec();
    panic!("the stand-in could not be run: {error}");
}

fn accomplice() {
    let mut socket = UnixStream::from(std::io::stdin().lock().as_fd_owned());
    let mut challenge = [0u8; 32];
    socket
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    if socket.read_exact(&mut challenge).is_ok() {
        let _ = socket.write_all(&challenge);
    }
    // Until the door closes the socket.
    let _ = socket.read_to_end(&mut Vec::new());
}

trait AsFdOwned {
    fn as_fd_owned(&self) -> OwnedFd;
}

impl AsFdOwned for std::io::StdinLock<'_> {
    fn as_fd_owned(&self) -> OwnedFd {
        use std::os::fd::AsFd;
        self.as_fd().try_clone_to_owned().unwrap()
    }
}

fn rerun(mode: &str, path: &Path) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", "the_child", "--nocapture"])
        .env(MODE, mode)
        .env(DOOR, path)
        .stdout(Stdio::null());
    for name in LOADER {
        command.env_remove(name);
    }
    command
}

#[test]
fn an_owner_that_knocks_comes_in_and_one_that_goes_private_on_the_way_too() {
    let (name, me, kept) = this_program();
    for mode in ["honest", "private"] {
        let door = Door::open(mode, probe(me, name));
        let _child = Running(rerun(mode, &door.path).spawn().unwrap());
        let verdict = door.verdict();
        assert_eq!(verdict.is_ok(), kept, "{mode}: {verdict:?}");
    }
}

#[test]
fn a_program_that_is_not_an_owner_does_not_come_in() {
    let (name, me, _) = this_program();
    let door = Door::open("stranger", probe(me + 1, name));
    let _child = Running(rerun("honest", &door.path).spawn().unwrap());
    assert!(door.verdict().is_err());
}

/// N-01: the first look sees the installed file, since the attacker became it, and the proof
/// comes from the accomplice that holds the socket: the kernel says so, and it is refused.
#[test]
fn a_connection_whose_process_became_the_installed_program_is_not_let_in() {
    let file = stand_in();
    let name: &'static str = file
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned()
        .leak();
    let door = Door::open("n01", probe_after_exec(0, name, file.clone()));
    let attacker = rerun("attacker", &door.path)
        .env(STAND_IN, &file)
        .spawn()
        .unwrap();
    let _attacker = Running(attacker);
    assert_eq!(
        door.verdict(),
        Err(Refused(
            "the frame was written by another process than the one that connected"
        ))
    );
}

struct Echo;

#[zbus::interface(name = "org.example.Echo")]
impl Echo {
    fn echo(&self, said: String) -> String {
        said
    }
}

/// What came in speaks D-Bus peer to peer with the service: a call that names a destination, as
/// the proxies of the services do, is answered by the objects served on the connection.
#[tokio::test(flavor = "multi_thread")]
async fn an_owner_that_came_in_speaks_dbus_with_the_service() {
    let (name, me, kept) = this_program();
    if !kept {
        return;
    }
    let folder = std::env::temp_dir().join(format!("sysdeck-door-p2p-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("door.sock");
    let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
    let probes = door::Probes {
        owner: Some(std::sync::Arc::new(probe(me, name))),
        prompter: None,
    };
    let mut entered = door::listen(listener, probes, "test");
    let serving = tokio::spawn(async move {
        let inside = entered.recv().await.unwrap();
        let connection = zbus::connection::Builder::unix_stream(inside.stream)
            .server(zbus::Guid::generate())
            .p2p()
            .serve_at("/echo", Echo)
            .build()
            .await
            .unwrap();
        (connection, inside.turn)
    });
    let client = door::connection(&path, Role::Owner, || {}).await.unwrap();
    let _served = serving.await.unwrap();
    let proxy = zbus::Proxy::new(&client, "org.example.Echo", "/echo", "org.example.Echo")
        .await
        .unwrap();
    let said: String = proxy.call("Echo", &("through the door",)).await.unwrap();
    assert_eq!(said, "through the door");
    let _ = fs::remove_dir_all(&folder);
}

/// A HELLO that is right but carries a descriptor is not the frame.
#[test]
fn a_frame_that_carries_a_descriptor_lets_nobody_in() {
    let (name, me, _) = this_program();
    let door = Door::open("carried", probe(me, name));
    let mut stream = UnixStream::connect(&door.path).unwrap();
    stream.read_exact(&mut [0u8; 1]).unwrap();
    let file = fs::File::open("/dev/null").unwrap();
    use std::os::fd::AsFd;
    channel::send(&stream, b"SDKD1\0\x01\0", Some(file.as_fd())).unwrap();
    assert_eq!(
        door.verdict(),
        Err(Refused("it said something that is not the frame"))
    );
}

#[test]
fn a_frame_that_is_not_the_frame_or_comes_too_late_lets_nobody_in() {
    let (name, me, _) = this_program();
    for (label, what) in [
        ("garbage", &b"GET / HTTP/1.1\r\n"[..]),
        ("short", &b"SDKD1"[..]),
        ("silent", &b""[..]),
    ] {
        let door = Door::open(label, probe(me, name));
        let mut stream = UnixStream::connect(&door.path).unwrap();
        let mut ready = [0u8; 1];
        stream.read_exact(&mut ready).unwrap();
        stream.write_all(what).unwrap();
        if label == "short" {
            // A frame cut in two is two frames, neither of which is HELLO.
            stream.write_all(b"\0\x01\0").unwrap();
        }
        let started = Instant::now();
        assert!(door.verdict().is_err(), "{label}");
        assert!(started.elapsed() < Duration::from_secs(15), "{label}");
        let mut rest = Vec::new();
        let _ = BufReader::new(stream).read_until(b'\n', &mut rest);
    }
}
