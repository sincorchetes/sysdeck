//! These start a PipeWire of their own in a folder of their own, so nothing of the session is
//! touched, and follow a screen that is made up. Without `pipewire` on the path they say so
//! and pass: the machine of the user has it, a bare one may not.

use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use futures_lite::future::block_on;

use super::*;
use crate::capture::XRGB8888;

const SPEC: Spec = Spec {
    width: 64,
    height: 32,
    format: XRGB8888,
    stride: 256,
};

/// What a daemon needs for programs to make streams: no devices, no session manager.
const MINIMAL: &str = "
context.properties = {
    core.daemon = true
    core.name = pipewire-0
}
context.spa-libs = {
    support.* = support/libspa-support
}
context.modules = [
    { name = libpipewire-module-rt flags = [ ifexists nofail ] }
    { name = libpipewire-module-protocol-native }
    { name = libpipewire-module-access }
    { name = libpipewire-module-client-node }
    { name = libpipewire-module-adapter }
    { name = libpipewire-module-metadata }
    { name = libpipewire-module-link-factory }
]
";

/// A PipeWire that lives while this does, and takes its folder with it.
struct Daemon {
    child: Child,
    folder: PathBuf,
}

impl Daemon {
    fn start(name: &str) -> Option<Self> {
        let folder =
            std::env::temp_dir().join(format!("sysdeck-portal-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).ok()?;
        // Not the configuration of the user: it may need modules this test has no use for.
        let config = folder.join("minimal.conf");
        fs::write(&config, MINIMAL).ok()?;
        let child = Command::new("pipewire")
            .arg("-c")
            .arg(&config)
            .env("PIPEWIRE_RUNTIME_DIR", &folder)
            .env("XDG_RUNTIME_DIR", &folder)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok();
        let Some(child) = child else {
            let _ = fs::remove_dir_all(&folder);
            return None;
        };
        let daemon = Self { child, folder };
        let socket = daemon.socket();
        let started = Instant::now();
        while !socket.exists() {
            if started.elapsed() > Duration::from_secs(10) {
                return None;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Some(daemon)
    }

    fn socket(&self) -> PathBuf {
        self.folder.join("pipewire-0")
    }

    /// What `pw-dump` says is there, or nothing if it cannot be asked.
    fn dump(&self) -> Option<String> {
        let out = Command::new("pw-dump")
            .env("PIPEWIRE_RUNTIME_DIR", &self.folder)
            .env("XDG_RUNTIME_DIR", &self.folder)
            .output()
            .ok()?;
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// A screen that is a gradient and changes about twenty times a second.
fn gradient() -> Follower {
    Box::new(|feeding: Feeding| {
        let _ = feeding.spec.send(Ok(SPEC));
        let mut shade = 0u8;
        while !feeding.stop.load(Ordering::Relaxed) {
            shade = shade.wrapping_add(7);
            let pixels = vec![shade; (SPEC.stride * SPEC.height) as usize];
            let picture = Picture {
                width: SPEC.width,
                height: SPEC.height,
                format: SPEC.format,
                stride: SPEC.stride,
                pixels,
            };
            *feeding.slot.lock().unwrap() = Some(picture);
            if feeding.tell.send(Message::Frame).is_err() {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        let _ = feeding.tell.send(Message::Quit);
    })
}

/// Waits for a node on another thread, so that a mistake is a failure and not a hang.
fn node_of(wait: oneshot::Receiver<Result<u32, String>>) -> Option<Result<u32, String>> {
    let (tell, answer) = mpsc::channel();
    thread::spawn(move || {
        let _ = tell.send(block_on(wait));
    });
    answer.recv_timeout(Duration::from_secs(15)).ok().flatten()
}

fn wait_until(mut condition: impl FnMut() -> bool) -> bool {
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(10) {
        if condition() {
            return true;
        }
        thread::sleep(Duration::from_millis(100));
    }
    false
}

#[test]
fn a_stream_with_a_node_is_made_and_goes_away_when_the_share_stops() {
    let Some(daemon) = Daemon::start("node") else {
        eprintln!("no pipewire here: not tried");
        return;
    };
    let (share, node) = start_with(gradient(), Some(daemon.socket()));
    let node = node_of(node).expect("an answer").expect("a node");
    assert!(node > 0);
    let Some(dump) = daemon.dump() else {
        eprintln!("no pw-dump here: the node was not looked for");
        return;
    };
    assert!(dump.contains("sysdeck-screen"), "{dump}");
    assert!(
        dump.contains("\"media.class\": \"Stream/Output/Video\""),
        "{dump}"
    );
    share.stop();
    let gone = wait_until(|| daemon.dump().is_some_and(|d| !d.contains("sysdeck-screen")));
    assert!(gone, "the stream was still there after the share stopped");
}

#[test]
fn a_screen_that_cannot_be_followed_is_an_error_and_no_node() {
    let Some(daemon) = Daemon::start("error") else {
        eprintln!("no pipewire here: not tried");
        return;
    };
    let broken: Follower = Box::new(|feeding: Feeding| {
        let _ = feeding.spec.send(Err("no such screen".to_owned()));
        let _ = feeding.tell.send(Message::Quit);
    });
    let (_share, node) = start_with(broken, Some(daemon.socket()));
    // Nothing is answered: the thread ended with the error, and the waiting program is let go.
    assert_eq!(node_of(node), None);
}

#[test]
fn a_pipewire_that_is_not_there_is_not_waited_for() {
    let nowhere = std::env::temp_dir().join("sysdeck-portal-no-such-pipewire");
    let (_share, node) = start_with(gradient(), Some(nowhere));
    assert_eq!(node_of(node), None);
}

/// The first port of `pw-link` (`-o` for outputs, `-i` for inputs) of a node with that name.
fn port_of(daemon: &Daemon, kind: &str, node: &str) -> Option<String> {
    let listed = Command::new("pw-link")
        .arg(kind)
        .env("PIPEWIRE_RUNTIME_DIR", &daemon.folder)
        .env("XDG_RUNTIME_DIR", &daemon.folder)
        .output()
        .ok()?;
    String::from_utf8_lossy(&listed.stdout)
        .lines()
        .find(|line| line.starts_with(node))
        .map(str::to_owned)
}

#[test]
fn a_program_that_reads_the_stream_gets_the_picture_that_was_drawn() {
    let Some(daemon) = Daemon::start("read") else {
        eprintln!("no pipewire here: not tried");
        return;
    };
    let (_share, node) = start_with(gradient(), Some(daemon.socket()));
    node_of(node).expect("an answer").expect("a node");
    let (ready_tx, ready) = mpsc::channel();
    let (got_tx, got) = mpsc::channel();
    let _reader = reader::read_one(daemon.socket(), SPEC, ready_tx, got_tx);
    ready
        .recv_timeout(Duration::from_secs(10))
        .expect("a reader");
    let mut ports = None;
    let linked = wait_until(|| {
        ports = port_of(&daemon, "-o", "sysdeck-screen").zip(port_of(&daemon, "-i", "test-reader"));
        ports.is_some()
    });
    assert!(
        linked,
        "the ports were not there: {}",
        daemon.dump().unwrap_or_default()
    );
    let (from, to) = ports.expect("ports");
    let status = Command::new("pw-link")
        .args([&from, &to])
        .env("PIPEWIRE_RUNTIME_DIR", &daemon.folder)
        .env("XDG_RUNTIME_DIR", &daemon.folder)
        .status()
        .expect("pw-link");
    assert!(status.success(), "could not link {from} to {to}");
    let picture = got
        .recv_timeout(Duration::from_secs(10))
        .expect("a picture");
    assert_eq!(picture.size, SPEC.stride * SPEC.height);
    assert_eq!(i64::from(picture.stride), i64::from(SPEC.stride));
    // The gradient fills every byte with the same shade, which is not zero.
    assert_ne!(picture.first_byte, 0);
}
