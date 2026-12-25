#![allow(clippy::unwrap_used)]

//! Sockets by path: from Landlock 9 (Linux 7.3) an isolated process reaches only those it was
//! left. On an older kernel the right does not exist: the tests then say what is true there, that
//! they are still reachable, and the ones that hold something back run only on a newer kernel.

use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::parent_id;
use std::path::PathBuf;

use super::tests::{CHILD, in_a_child, refused};
use super::*;

const HELD: &str = "sockets_tests::a_socket_by_path_is_reached_only_where_it_was_left";
const FREE: &str = "sockets_tests::a_program_that_is_only_confined_still_reaches_every_socket";

/// Where the test, outside, puts the sockets; the child finds it from the process that ran it.
fn sockets_dir(test_process: u32, label: &str) -> PathBuf {
    std::env::temp_dir().join(format!("sysdeck-confine-sockets-{label}-{test_process}"))
}

/// Two folders with a socket each, listening until the guard goes: one the child is to be left, one
/// it is not.
struct Outside {
    dir: PathBuf,
    _listeners: [UnixListener; 2],
}

impl Outside {
    fn new(label: &str) -> Self {
        let dir = sockets_dir(std::process::id(), label);
        let _ = std::fs::remove_dir_all(&dir);
        for folder in ["granted", "outside"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let listen = |folder: &str| UnixListener::bind(dir.join(folder).join("s")).unwrap();
        Self {
            _listeners: [listen("granted"), listen("outside")],
            dir,
        }
    }
}

impl Drop for Outside {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn held_child(root: PathBuf) {
    let dir = sockets_dir(parent_id(), "held");
    let (granted, outside) = (dir.join("granted"), dir.join("outside/s"));
    let own = root.join("a");
    // A socket that is not there is a mistake where it can be held back, and left out where not.
    let missing = dir.join("missing");
    let tried = isolate_places(&[Place::Socket(&missing)]);
    assert_eq!(tried.is_err(), holds_back_path_sockets(), "{tried:?}");
    match isolate_places(&[
        Place::Folder(&own),
        Place::Socket(&own),
        Place::Socket(&granted),
    ]) {
        Ok(Confined::Not) => return println!("SKIPPED"),
        Ok(_) => {}
        Err(error) => panic!("{error}"),
    }
    if !holds_back_path_sockets() {
        // The gap of an older kernel, said and not hidden: nothing holds the connection back.
        UnixStream::connect(&outside).unwrap();
        return println!("OLD_KERNEL");
    }
    UnixStream::connect(granted.join("s")).unwrap();
    // Its own folder, where it may bind and be connected to.
    let socket = own.join("own");
    let listener = UnixListener::bind(&socket).unwrap();
    UnixStream::connect(&socket).unwrap();
    drop(listener);
    assert!(refused(UnixStream::connect(&outside).unwrap_err()));
    println!("HELD_BACK");
}

#[test]
fn a_socket_by_path_is_reached_only_where_it_was_left() {
    if let Some(root) = std::env::var_os(CHILD) {
        return held_child(PathBuf::from(root));
    }
    let _outside = Outside::new("held");
    let said = in_a_child(HELD, "held");
    if holds_back_path_sockets() {
        assert!(
            said.contains("HELD_BACK") || said.contains("SKIPPED"),
            "{said}"
        );
    } else {
        assert!(
            said.contains("OLD_KERNEL") || said.contains("SKIPPED"),
            "{said}"
        );
    }
}

#[test]
fn a_program_that_is_only_confined_still_reaches_every_socket() {
    if let Some(root) = std::env::var_os(CHILD) {
        let dir = sockets_dir(parent_id(), "free");
        let own = PathBuf::from(root).join("a");
        // `Socket` is for `isolate_places` alone: a place that is not there does not matter here.
        let places = [Place::Folder(&own), Place::Socket(&dir.join("missing"))];
        match confine_places(&places) {
            Ok(Confined::Not) => return println!("SKIPPED"),
            Ok(_) => {}
            Err(error) => panic!("{error}"),
        }
        UnixStream::connect(dir.join("outside/s")).unwrap();
        return println!("FREE");
    }
    let _outside = Outside::new("free");
    let said = in_a_child(FREE, "free");
    assert!(said.contains("FREE") || said.contains("SKIPPED"), "{said}");
}
