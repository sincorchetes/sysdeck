//! The connection over a real unix socket, against a fake daemon on a private path.

use std::{
    io::{Read, Write},
    os::unix::{
        fs::MetadataExt,
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use sysdeck_libvirt_rpc::{
    ClientError, Error, Header, Kind, Mode, Packet, Status,
    protocol::PROGRAM,
    unix::{connect_at, system_socket},
    xdr::Writer,
};
use sysdeck_testutil::TempDir;

const URI: &str = "qemu:///system";

fn mine(dir: &TempDir) -> u32 {
    std::fs::metadata(dir.path()).unwrap().uid()
}

fn daemon(
    dir: &TempDir,
    script: impl FnOnce(UnixStream) + Send + 'static,
) -> (PathBuf, JoinHandle<()>) {
    let path = dir.path().join("sock");
    let listener = UnixListener::bind(&path).unwrap();
    let handle = thread::spawn(move || script(listener.accept().unwrap().0));
    (path, handle)
}

fn answer(stream: &mut UnixStream, call: &Packet, payload: &[u8]) {
    let header = Header {
        kind: Kind::Reply,
        status: Status::Ok,
        ..call.header
    };
    Packet::new(header, payload.to_vec()).write(stream).unwrap();
}

fn connect(path: &Path, uid: u32, budget: Duration) -> Result<(), ClientError> {
    connect_at(path, uid, URI, Mode::ReadWrite, budget).map(|connection| connection.close())
}

#[test]
fn it_opens_the_connection_with_a_daemon_that_asks_for_nothing() {
    let dir = TempDir::new("rpc-open");
    let (path, daemon) = daemon(&dir, |mut stream| {
        let list = Packet::read(&mut stream).unwrap();
        assert_eq!((list.header.procedure, list.header.program), (66, PROGRAM));
        answer(&mut stream, &list, &[0, 0, 0, 1, 0, 0, 0, 0]);
        let open = Packet::read(&mut stream).unwrap();
        let mut expected = Writer::new();
        expected.u32(1).string("uri", URI, 64).unwrap().u32(0);
        assert_eq!(open.header.procedure, 1);
        assert_eq!(open.payload, expected.into_bytes());
        answer(&mut stream, &open, &[]);
        let close = Packet::read(&mut stream).unwrap();
        assert_eq!(close.header.procedure, 2);
    });
    assert_eq!(connect(&path, mine(&dir), Duration::from_secs(5)), Ok(()));
    daemon.join().unwrap();
}

#[test]
fn a_socket_of_another_user_gets_not_one_byte() {
    let dir = TempDir::new("rpc-peer");
    let (path, daemon) = daemon(&dir, |mut stream| {
        let mut byte = [0u8; 1];
        assert_eq!(
            stream.read(&mut byte).unwrap(),
            0,
            "the client sent something"
        );
    });
    let other = mine(&dir) + 1;
    assert_eq!(
        connect(&path, other, Duration::from_secs(5)),
        Err(ClientError::WrongPeer {
            expected: other,
            found: mine(&dir)
        })
    );
    daemon.join().unwrap();
}

#[test]
fn a_silent_daemon_costs_the_budget_and_no_more() {
    let dir = TempDir::new("rpc-silent");
    let (path, daemon) = daemon(&dir, |mut stream| {
        let _ = Packet::read(&mut stream);
        thread::sleep(Duration::from_millis(800));
    });
    let started = Instant::now();
    let result = connect(&path, mine(&dir), Duration::from_millis(200));
    assert_eq!(
        result,
        Err(ClientError::Codec(Error::Io(std::io::ErrorKind::TimedOut)))
    );
    assert!(started.elapsed() < Duration::from_millis(700));
    daemon.join().unwrap();
}

#[test]
fn a_daemon_that_drips_bytes_cannot_stretch_the_budget() {
    let dir = TempDir::new("rpc-drip");
    let (path, daemon) = daemon(&dir, |mut stream| {
        let _ = Packet::read(&mut stream);
        for byte in 100u32.to_be_bytes().iter().chain(&[0u8; 40]) {
            if stream.write_all(&[*byte]).is_err() {
                return;
            }
            thread::sleep(Duration::from_millis(60));
        }
    });
    let started = Instant::now();
    let result = connect(&path, mine(&dir), Duration::from_millis(300));
    assert_eq!(
        result,
        Err(ClientError::Codec(Error::Io(std::io::ErrorKind::TimedOut)))
    );
    assert!(
        started.elapsed() < Duration::from_millis(1200),
        "{:?}",
        started.elapsed()
    );
    daemon.join().unwrap();
}

#[test]
fn a_daemon_that_closes_in_the_middle_of_the_handshake_is_an_error() {
    let dir = TempDir::new("rpc-close");
    let (path, daemon) = daemon(&dir, |mut stream| {
        let list = Packet::read(&mut stream).unwrap();
        let mut bytes = Packet::new(
            Header {
                kind: Kind::Reply,
                ..list.header
            },
            vec![0; 8],
        )
        .encode()
        .unwrap();
        bytes.truncate(bytes.len() - 5);
        stream.write_all(&bytes).unwrap();
    });
    assert_eq!(
        connect(&path, mine(&dir), Duration::from_secs(5)),
        Err(ClientError::Codec(Error::Truncated))
    );
    daemon.join().unwrap();
}

#[test]
fn a_socket_that_is_not_there_is_an_io_error() {
    let dir = TempDir::new("rpc-missing");
    let result = connect(&dir.path().join("none"), mine(&dir), Duration::from_secs(1));
    assert_eq!(
        result,
        Err(ClientError::Codec(Error::Io(std::io::ErrorKind::NotFound)))
    );
}

#[test]
fn each_mode_has_its_socket() {
    assert_eq!(
        system_socket(Mode::ReadWrite),
        Path::new("/run/libvirt/libvirt-sock")
    );
    assert_eq!(
        system_socket(Mode::ReadOnly),
        Path::new("/run/libvirt/libvirt-sock-ro")
    );
}

#[test]
fn every_call_gets_the_whole_budget_again() {
    let dir = TempDir::new("rpc-budget");
    let (path, daemon) = daemon(&dir, |mut stream| {
        for (procedure, payload) in [(66, vec![0, 0, 0, 1, 0, 0, 0, 0]), (1, vec![]), (2, vec![])] {
            let call = Packet::read(&mut stream).unwrap();
            assert_eq!(call.header.procedure, procedure);
            thread::sleep(Duration::from_millis(250));
            answer(&mut stream, &call, &payload);
        }
    });
    let started = Instant::now();
    assert_eq!(
        connect(&path, mine(&dir), Duration::from_millis(500)),
        Ok(())
    );
    assert!(started.elapsed() > Duration::from_millis(700));
    daemon.join().unwrap();
}
