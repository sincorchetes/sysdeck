#![allow(clippy::unwrap_used)]

use std::io::{Read, Write};
use std::os::unix::fs::symlink;
use std::os::unix::net::{UnixListener, UnixStream};

use sysdeck_testutil::TempDir;

use super::*;

fn pair() -> (SocketWire, UnixStream) {
    let (ours, theirs) = UnixStream::pair().unwrap();
    (SocketWire::new(ours).unwrap(), theirs)
}

const SOON: u64 = 2_000;

#[test]
fn a_line_is_read_without_its_end_of_line() {
    let (mut wire, mut client) = pair();
    client.write_all(b"thaw\n").unwrap();
    assert_eq!(wire.read_line(SOON), Ok(Line::Text("thaw".to_owned())));
}

#[test]
fn nothing_past_the_end_of_the_line_is_taken() {
    let (mut wire, mut client) = pair();
    client.write_all(b"one\ntwo\n").unwrap();
    assert_eq!(wire.read_line(SOON), Ok(Line::Text("one".to_owned())));
    assert!(wire.pending());
    assert_eq!(wire.read_line(SOON), Ok(Line::Text("two".to_owned())));
    assert!(!wire.pending());
}

#[test]
fn an_empty_line_is_a_line() {
    let (mut wire, mut client) = pair();
    client.write_all(b"\n").unwrap();
    assert_eq!(wire.read_line(SOON), Ok(Line::Text(String::new())));
}

#[test]
fn a_closed_connection_is_the_end_whether_or_not_the_line_was_whole() {
    let (mut wire, client) = pair();
    drop(client);
    assert_eq!(wire.read_line(SOON), Ok(Line::Eof));
    let (mut wire, mut client) = pair();
    client.write_all(b"freeze 00").unwrap();
    drop(client);
    assert_eq!(wire.read_line(SOON), Ok(Line::Eof));
}

#[test]
fn a_silent_client_gets_the_time_and_not_a_moment_more() {
    let (mut wire, _client) = pair();
    let start = Instant::now();
    assert_eq!(wire.read_line(60), Err(WireError::Timeout));
    let spent = start.elapsed();
    assert!(spent >= Duration::from_millis(60), "{spent:?}");
    assert!(spent < Duration::from_millis(1_500), "{spent:?}");
}

#[test]
fn a_client_that_sends_a_byte_at_a_time_does_not_get_more_time() {
    let (mut wire, mut client) = pair();
    let feeder = std::thread::spawn(move || {
        for _ in 0..40 {
            if client.write_all(b"a").is_err() {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        client
    });
    let start = Instant::now();
    assert_eq!(wire.read_line(150), Err(WireError::Timeout));
    assert!(start.elapsed() < Duration::from_millis(1_000));
    drop(feeder.join().unwrap());
}

#[test]
fn the_limit_is_the_line_and_not_a_byte_more() {
    let (mut wire, mut client) = pair();
    let mut whole = vec![b'a'; MAX_LINE];
    whole.push(b'\n');
    client.write_all(&whole).unwrap();
    assert_eq!(wire.read_line(SOON), Ok(Line::Text("a".repeat(MAX_LINE))));
    let mut over = vec![b'a'; MAX_LINE + 1];
    over.push(b'\n');
    client.write_all(&over).unwrap();
    assert_eq!(wire.read_line(SOON), Err(WireError::TooLong));
}

#[test]
fn a_line_that_never_ends_is_refused_at_the_limit_and_not_buffered() {
    let (mut wire, mut client) = pair();
    client.write_all(&vec![b'a'; MAX_LINE * 4]).unwrap();
    assert_eq!(wire.read_line(SOON), Err(WireError::TooLong));
}

#[test]
fn bytes_that_are_not_text_are_refused() {
    let (mut wire, mut client) = pair();
    client.write_all(&[0xff, 0xfe, b'\n']).unwrap();
    assert_eq!(wire.read_line(SOON), Err(WireError::NotText));
}

#[test]
fn a_line_is_written_with_its_end_of_line() {
    let (mut wire, mut client) = pair();
    wire.write_line("ready 2", SOON).unwrap();
    let mut got = [0u8; 8];
    client.read_exact(&mut got).unwrap();
    assert_eq!(&got, b"ready 2\n");
}

#[test]
fn writing_to_a_client_that_went_is_an_error_and_not_a_signal() {
    let (mut wire, client) = pair();
    drop(client);
    assert_eq!(wire.write_line("ready 2", SOON), Err(WireError::Io));
}

#[test]
fn writing_to_a_client_that_does_not_read_gives_up_in_time() {
    let (mut wire, _client) = pair();
    let big = "a".repeat(MAX_LINE);
    let start = Instant::now();
    let mut result = Ok(());
    for _ in 0..4_000 {
        result = wire.write_line(&big, 40);
        if result.is_err() {
            break;
        }
    }
    assert_eq!(result, Err(WireError::Timeout));
    assert!(start.elapsed() < Duration::from_secs(20));
}

#[test]
fn the_peer_is_who_the_kernel_says() {
    let (wire, _client) = pair();
    assert_eq!(wire.peer_uid(), Some(rustix::process::geteuid().as_raw()));
}

#[test]
fn the_owner_of_a_socket_is_read_from_its_path() {
    let dir = TempDir::new("guest-run-owner");
    let path = dir.path().join("s.sock");
    let _listener = UnixListener::bind(&path).unwrap();
    assert_eq!(socket_owner(&path), Ok(rustix::process::geteuid().as_raw()));
}

#[test]
fn what_is_not_a_socket_has_no_owner_that_counts() {
    let dir = TempDir::new("guest-run-owner");
    let file = dir.path().join("file");
    std::fs::write(&file, b"x").unwrap();
    assert_eq!(socket_owner(&file), Err(OwnerError::NotASocket));
    assert_eq!(socket_owner(dir.path()), Err(OwnerError::NotASocket));
    let real = dir.path().join("s.sock");
    let _listener = UnixListener::bind(&real).unwrap();
    let link = dir.path().join("link");
    symlink(&real, &link).unwrap();
    assert_eq!(socket_owner(&link), Err(OwnerError::NotASocket));
    assert!(matches!(
        socket_owner(&dir.path().join("none")),
        Err(OwnerError::Io(_))
    ));
}

#[test]
fn a_reply_that_has_to_wait_for_a_slow_reader_is_written_when_it_reads() {
    let (mut wire, mut client) = pair();
    let big = "a".repeat(MAX_LINE);
    while wire.write_line(&big, 20).is_ok() {}
    let reader = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        let mut sink = vec![0u8; 1 << 20];
        let _ = client.read(&mut sink);
        client
    });
    assert_eq!(wire.write_line("ready 2", SOON), Ok(()));
    drop(reader.join().unwrap());
}
