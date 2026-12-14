//! These start a PipeWire of their own in a folder of their own, so nothing of the session is
//! touched, and follow a screen that is made up. Without `pipewire` on the path they say so
//! and pass: the machine of the user has it, a bare one may not.

use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use futures_lite::future::block_on;

use super::daemon::Daemon;
use super::*;
use sysdeck_capture::XRGB8888;

const SPEC: Spec = Spec {
    width: 64,
    height: 32,
    format: XRGB8888,
    stride: 256,
};

/// A picture of a screen like `spec`, every byte of the same shade.
fn shaded(spec: Spec, shade: u8) -> Picture {
    Picture {
        width: spec.width,
        height: spec.height,
        format: spec.format,
        stride: spec.stride,
        pixels: vec![shade; (spec.stride * spec.height) as usize],
    }
}

/// The screen made smaller: what a change of resolution looks like to the stream.
const SMALL: Spec = Spec {
    width: 32,
    height: 16,
    format: XRGB8888,
    stride: 128,
};

/// A screen that is a gradient and changes about twenty times a second. After `resize_after`
/// pictures, if there is a number, it is `SMALL`.
fn screen(resize_after: Option<u32>) -> Follower {
    Box::new(move |feeding: Feeding| {
        let _ = feeding.spec.send(Ok(SPEC));
        let (mut shade, mut sent, mut now) = (0u8, 0u32, SPEC);
        while !feeding.stop.load(Ordering::Relaxed) {
            if resize_after == Some(sent) {
                now = SMALL;
                if feeding.tell.send(Message::Format(now)).is_err() {
                    break;
                }
            }
            shade = shade.wrapping_add(7);
            *feeding.slot.lock().unwrap() = Some(shaded(now, shade));
            sent += 1;
            if feeding.tell.send(Message::Frame).is_err() {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        let _ = feeding.tell.send(Message::Quit);
    })
}

fn gradient() -> Follower {
    screen(None)
}

/// Waits for a node on another thread, so that a mistake is a failure and not a hang.
fn node_of(wait: oneshot::Receiver<Result<Started, String>>) -> Option<Result<Started, String>> {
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
    let node = node_of(node).expect("an answer").expect("a node").node;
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

/// Links the output of the stream to the reader, as a session manager would.
fn link(daemon: &Daemon) {
    let mut ports = None;
    let found = wait_until(|| {
        ports = port_of(daemon, "-o", "sysdeck-screen").zip(port_of(daemon, "-i", "test-reader"));
        ports.is_some()
    });
    assert!(
        found,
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
}

/// A share of `follower` with a reader linked to it.
fn read(
    daemon: &Daemon,
    style: reader::Style,
    follower: Follower,
) -> (
    Share,
    mpsc::Receiver<reader::Got>,
    std::thread::JoinHandle<()>,
) {
    let (share, node) = start_with(follower, Some(daemon.socket()));
    node_of(node).expect("an answer").expect("a node");
    let (ready_tx, ready) = mpsc::channel();
    let (got_tx, got) = mpsc::channel();
    let reader = reader::read(style, daemon.socket(), ready_tx, got_tx);
    ready
        .recv_timeout(Duration::from_secs(10))
        .expect("a reader");
    link(daemon);
    (share, got, reader)
}

#[test]
fn a_program_that_reads_the_stream_gets_the_picture_that_was_drawn() {
    let Some(daemon) = Daemon::start("read") else {
        eprintln!("no pipewire here: not tried");
        return;
    };
    let (_share, got, _reader) = read(&daemon, reader::Style::Plain, gradient());
    let picture = got
        .recv_timeout(Duration::from_secs(10))
        .expect("a picture");
    assert_eq!(picture.size, SPEC.stride * SPEC.height);
    assert_eq!(i64::from(picture.stride), i64::from(SPEC.stride));
    assert_eq!(picture.screen, (SPEC.width, SPEC.height));
    // The gradient fills every byte with the same shade, which is not zero.
    assert_ne!(picture.first_byte, 0);
}

#[test]
fn a_program_that_takes_only_memptr_or_dmabuf_as_obs_does_gets_pictures_too() {
    let Some(daemon) = Daemon::start("obs") else {
        eprintln!("no pipewire here: not tried");
        return;
    };
    let (_share, got, _reader) = read(&daemon, reader::Style::Obs, gradient());
    let picture = got
        .recv_timeout(Duration::from_secs(10))
        .expect("a picture");
    assert_eq!(picture.size, SPEC.stride * SPEC.height);
    assert_ne!(picture.first_byte, 0);
}

#[test]
fn a_change_of_size_is_told_to_the_reader_and_the_pictures_go_on() {
    let Some(daemon) = Daemon::start("resize") else {
        eprintln!("no pipewire here: not tried");
        return;
    };
    let (_share, got, _reader) = read(&daemon, reader::Style::Plain, screen(Some(20)));
    let started = Instant::now();
    let (mut before, mut after) = (None, None);
    while started.elapsed() < Duration::from_secs(15) && after.is_none() {
        let Ok(picture) = got.recv_timeout(Duration::from_secs(5)) else {
            break;
        };
        if picture.screen == (SPEC.width, SPEC.height) {
            before = Some(picture);
        } else if picture.screen == (SMALL.width, SMALL.height) {
            after = Some(picture);
        }
    }
    let before = before.expect("a picture of the size before");
    let after = after.expect("a picture of the size after");
    assert_eq!(before.size, SPEC.stride * SPEC.height);
    // What came is as big as the new size says, not what was left of the old one.
    assert_eq!(after.size, SMALL.stride * SMALL.height);
    assert_eq!(i64::from(after.stride), i64::from(SMALL.stride));
}
