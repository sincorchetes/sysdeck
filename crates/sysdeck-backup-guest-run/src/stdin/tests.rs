#![allow(clippy::unwrap_used)]

use std::net::TcpListener;
use std::os::unix::net::{UnixDatagram, UnixListener};

use sysdeck_testutil::TempDir;

use super::*;

#[test]
fn a_unix_stream_is_a_connection() {
    let (ours, _theirs) = UnixStream::pair().unwrap();
    assert!(connection_from(OwnedFd::from(ours)).is_ok());
}

#[test]
fn a_listening_socket_that_is_unix_and_stream_is_too_and_nothing_else_is() {
    let dir = TempDir::new("guest-run-stdin");
    let listener = UnixListener::bind(dir.path().join("s")).unwrap();
    assert!(connection_from(OwnedFd::from(listener)).is_ok());

    let datagram = UnixDatagram::unbound().unwrap();
    assert_eq!(
        connection_from(OwnedFd::from(datagram)).err(),
        Some(NotAConnection)
    );
    let tcp = TcpListener::bind("127.0.0.1:0").unwrap();
    assert_eq!(
        connection_from(OwnedFd::from(tcp)).err(),
        Some(NotAConnection)
    );
    let file = std::fs::File::open("/dev/null").unwrap();
    assert_eq!(
        connection_from(OwnedFd::from(file)).err(),
        Some(NotAConnection)
    );
}
