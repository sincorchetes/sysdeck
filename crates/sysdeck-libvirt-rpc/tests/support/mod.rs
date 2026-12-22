//! A fake daemon on a private socket, for the tests that go over a real unix socket.

#![allow(dead_code)]

pub mod act;
pub mod console;
pub mod fake;
pub mod guest;
pub mod stats;

use std::{
    os::unix::{
        fs::MetadataExt,
        net::{UnixListener, UnixStream},
    },
    path::PathBuf,
    thread::{self, JoinHandle},
};

use sysdeck_libvirt_rpc::{Header, Kind, Packet, Status, xdr::Writer};
use sysdeck_testutil::TempDir;

/// The user who owns the private folder: the one the client must find at the other end.
pub fn mine(dir: &TempDir) -> u32 {
    std::fs::metadata(dir.path()).unwrap().uid()
}

/// A daemon that runs `script` on the first connection it gets.
pub fn daemon(
    dir: &TempDir,
    script: impl FnOnce(UnixStream) + Send + 'static,
) -> (PathBuf, JoinHandle<()>) {
    let path = dir.path().join("sock");
    let listener = UnixListener::bind(&path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let handle = thread::spawn(move || script(accept(&listener)));
    (path, handle)
}

pub fn answer(stream: &mut UnixStream, call: &Packet, payload: &[u8]) {
    let header = Header {
        kind: Kind::Reply,
        status: Status::Ok,
        ..call.header
    };
    Packet::new(header, payload.to_vec()).write(stream).unwrap();
}

/// A refusal in the form of `remote_error`: the code, the domain 0 and the text.
pub fn refuse(stream: &mut UnixStream, call: &Packet, code: i32, text: &str) {
    let mut out = Writer::new();
    out.i32(code)
        .i32(0)
        .u32(1)
        .string("t", text, 4096)
        .unwrap()
        .i32(2);
    out.u32(0).u32(0).u32(0).u32(0).i32(0).i32(0).u32(0);
    let header = Header {
        kind: Kind::Reply,
        status: Status::Error,
        ..call.header
    };
    Packet::new(header, out.into_bytes()).write(stream).unwrap();
}

/// Answers the two calls of the handshake of a daemon that asks for no authentication.
pub fn handshake(stream: &mut UnixStream) {
    let list = Packet::read(stream).unwrap();
    answer(stream, &list, &[0, 0, 0, 1, 0, 0, 0, 0]);
    let open = Packet::read(stream).unwrap();
    answer(stream, &open, &[]);
}

/// The first client, or a failure if none comes: a test whose client never connected must not
/// wait for ever for the daemon to end.
fn accept(listener: &UnixListener) -> UnixStream {
    for _ in 0..300 {
        if let Ok((stream, _)) = listener.accept() {
            stream.set_nonblocking(false).unwrap();
            return stream;
        }
        thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("no client came to the fake daemon");
}
