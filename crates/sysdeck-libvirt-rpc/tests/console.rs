//! What only this transport can be asked about the console: a daemon that lies in the stream, a
//! guest that prints without end, and a console that is closed.

mod support;

use std::{
    io::{Read, Write},
    os::unix::net::UnixStream,
    thread,
    time::{Duration, Instant},
};

use support::{answer, daemon, fake::Fake, handshake, mine, refuse};
use sysdeck_libvirt::{Console, DomainUuid, HvError, Hypervisor, World, WorldDomain};
use sysdeck_libvirt_rpc::{
    DomainRef, Header, Kind, Packet, RpcHypervisor, Status,
    protocol::{PROGRAM, write},
    xdr::Writer,
};
use sysdeck_machine_spec::Connection;
use sysdeck_testutil::TempDir;

const BUDGET: Duration = Duration::from_secs(5);

fn uuid() -> DomainUuid {
    DomainUuid::parse(&WorldDomain::sample(0).raw.uuid).unwrap()
}

fn stream_packet(serial: u32, status: Status, payload: &[u8]) -> Packet {
    let header = Header {
        program: PROGRAM,
        version: 1,
        procedure: write::DOMAIN_OPEN_CONSOLE,
        kind: Kind::Stream,
        serial,
        status,
    };
    Packet::new(header, payload.to_vec())
}

/// A daemon that opens the console and then runs `script` with the serial of the call.
fn console_against(
    script: impl FnOnce(&mut UnixStream, u32) + Send + 'static,
) -> (Console, thread::JoinHandle<()>, TempDir) {
    let dir = TempDir::new("rpc-console");
    let (path, handle) = daemon(&dir, move |mut stream| {
        handshake(&mut stream);
        let lookup = Packet::read(&mut stream).unwrap();
        let mut out = Writer::new();
        DomainRef {
            name: "vm0".into(),
            uuid: uuid().to_bytes(),
            id: 7,
        }
        .write(&mut out)
        .unwrap();
        answer(&mut stream, &lookup, &out.into_bytes());
        let open = Packet::read(&mut stream).unwrap();
        assert_eq!(open.header.procedure, write::DOMAIN_OPEN_CONSOLE);
        answer(&mut stream, &open, &[]);
        script(&mut stream, open.header.serial);
    });
    let hv = RpcHypervisor::at(&path, mine(&dir), Connection::System, BUDGET);
    (hv.open_console(uuid()).unwrap(), handle, dir)
}

fn read_error(console: Console) -> std::io::Error {
    let mut sink = Vec::new();
    console
        .output
        .take(1 << 20)
        .read_to_end(&mut sink)
        .unwrap_err()
}

#[test]
fn a_chunk_larger_than_the_limit_is_refused() {
    let (console, daemon, _dir) = console_against(|stream, serial| {
        let big = vec![b'a'; (256 << 10) + 1];
        stream_packet(serial, Status::Continue, &big)
            .write(stream)
            .unwrap();
    });
    assert_eq!(read_error(console).kind(), std::io::ErrorKind::InvalidData);
    daemon.join().unwrap();
}

#[test]
fn a_chunk_of_exactly_the_limit_is_given() {
    let (console, daemon, _dir) = console_against(|stream, serial| {
        let big = vec![b'a'; 256 << 10];
        stream_packet(serial, Status::Continue, &big)
            .write(stream)
            .unwrap();
        stream_packet(serial, Status::Ok, &[])
            .write(stream)
            .unwrap();
    });
    let mut got = Vec::new();
    console.output.take(1 << 20).read_to_end(&mut got).unwrap();
    assert_eq!(got.len(), 256 << 10);
    daemon.join().unwrap();
}

#[test]
fn an_error_of_the_daemon_in_the_stream_says_what_it_said() {
    let (console, daemon, _dir) = console_against(|stream, serial| {
        let mut out = Writer::new();
        out.i32(1)
            .i32(0)
            .u32(1)
            .string("t", "the console went away", 64)
            .unwrap()
            .i32(2);
        out.u32(0).u32(0).u32(0).u32(0).i32(0).i32(0).u32(0);
        stream_packet(serial, Status::Error, &out.into_bytes())
            .write(stream)
            .unwrap();
    });
    let error = read_error(console);
    assert!(
        error.to_string().contains("the console went away"),
        "{error}"
    );
    daemon.join().unwrap();
}

#[test]
fn a_packet_that_is_not_of_this_stream_ends_it_with_an_error() {
    for what in ["serial", "kind", "program", "version", "procedure"] {
        let (console, daemon, _dir) = console_against(move |stream, serial| {
            let mut packet = stream_packet(serial, Status::Continue, b"hi");
            match what {
                "serial" => packet.header.serial = serial + 1,
                "kind" => packet.header.kind = Kind::Reply,
                "program" => packet.header.program = 0x6b65_6570,
                "version" => packet.header.version = 2,
                _ => packet.header.procedure = 1,
            }
            packet.write(stream).unwrap();
        });
        assert_eq!(
            read_error(console).kind(),
            std::io::ErrorKind::InvalidData,
            "{what}"
        );
        daemon.join().unwrap();
    }
}

#[test]
fn a_daemon_that_hangs_up_ends_the_console_and_does_not_hold_it() {
    let (console, daemon, _dir) = console_against(|stream, serial| {
        stream_packet(serial, Status::Continue, b"bye")
            .write(stream)
            .unwrap();
    });
    let mut got = Vec::new();
    console.output.take(1 << 20).read_to_end(&mut got).unwrap();
    assert_eq!(got, b"bye");
    daemon.join().unwrap();
}

#[test]
fn what_is_printed_is_given_piece_by_piece_and_empty_chunks_are_skipped() {
    let (mut console, daemon, _dir) = console_against(|stream, serial| {
        stream_packet(serial, Status::Continue, &[])
            .write(stream)
            .unwrap();
        stream_packet(serial, Status::Continue, b"0123456789")
            .write(stream)
            .unwrap();
        stream_packet(serial, Status::Ok, &[])
            .write(stream)
            .unwrap();
    });
    let mut piece = [0u8; 3];
    let mut got = Vec::new();
    loop {
        let count = console.output.read(&mut piece).unwrap();
        if count == 0 {
            break;
        }
        assert!(count <= 3);
        got.extend_from_slice(&piece[..count]);
    }
    assert_eq!(got, b"0123456789");
    daemon.join().unwrap();
}

#[test]
fn what_is_typed_goes_in_packets_of_bounded_size_and_closing_says_so() {
    let (seen, receive) = std::sync::mpsc::channel();
    let (mut console, daemon, _dir) = console_against(move |stream, serial| {
        loop {
            let Ok(packet) = Packet::read(stream) else {
                seen.send((Status::Error, 0, Vec::new())).unwrap();
                return;
            };
            assert_eq!(
                (packet.header.kind, packet.header.serial),
                (Kind::Stream, serial)
            );
            let finished = packet.header.status == Status::Ok;
            seen.send((packet.header.status, packet.payload.len(), packet.payload))
                .unwrap();
            if finished {
                return;
            }
        }
    });
    let typed: Vec<u8> = (0..40_000u32).map(|n| (n % 251) as u8).collect();
    console.input.write_all(&typed).unwrap();
    drop(console);
    let mut got = Vec::new();
    let mut last = None;
    for (status, len, payload) in receive.iter() {
        if status == Status::Continue {
            assert!(len <= 16 << 10, "a packet of {len} bytes");
            got.extend_from_slice(&payload);
        }
        last = Some((status, len));
    }
    assert_eq!(got, typed);
    assert_eq!(last, Some((Status::Ok, 0)), "the stream is finished, empty");
    daemon.join().unwrap();
}

#[test]
fn closing_the_console_frees_a_reader_that_was_waiting_for_the_guest() {
    let (console, daemon, _dir) = console_against(|stream, _| {
        // A guest that says nothing: the daemon keeps the stream open until the client goes.
        let _ = Packet::read(stream);
        let _ = Packet::read(stream);
    });
    let Console { input, mut output } = console;
    let reader = thread::spawn(move || {
        let mut byte = [0u8; 1];
        output.read(&mut byte)
    });
    thread::sleep(Duration::from_millis(200));
    let started = Instant::now();
    drop(input);
    assert_eq!(reader.join().unwrap().unwrap(), 0);
    assert!(started.elapsed() < Duration::from_secs(2));
    daemon.join().unwrap();
}

#[test]
fn a_refusal_of_polkit_for_the_console_is_denied() {
    let mut world = World::sample(1);
    world.domains[0].raw.state = 1;
    let fake = Fake::start(world);
    *fake.shared.deny.lock().unwrap() = Some(88);
    let hv = RpcHypervisor::at(&fake.path, fake.owner(), Connection::System, BUDGET);
    assert_eq!(hv.open_console(uuid()).unwrap_err(), HvError::Denied);
}

#[test]
fn a_console_that_cannot_be_opened_leaves_no_connection_behind() {
    let dir = TempDir::new("rpc-console-refused");
    let (path, daemon) = daemon(&dir, |mut stream| {
        handshake(&mut stream);
        let lookup = Packet::read(&mut stream).unwrap();
        let mut out = Writer::new();
        DomainRef {
            name: "vm0".into(),
            uuid: uuid().to_bytes(),
            id: 7,
        }
        .write(&mut out)
        .unwrap();
        answer(&mut stream, &lookup, &out.into_bytes());
        let open = Packet::read(&mut stream).unwrap();
        refuse(&mut stream, &open, 55, "the console is busy");
        assert!(
            Packet::read(&mut stream).is_err(),
            "the connection is closed"
        );
    });
    let hv = RpcHypervisor::at(&path, mine(&dir), Connection::System, BUDGET);
    assert!(matches!(hv.open_console(uuid()), Err(HvError::Failed(_))));
    daemon.join().unwrap();
}

#[test]
fn an_end_of_the_console_that_carries_data_is_an_error() {
    let (console, daemon, _dir) = console_against(|stream, serial| {
        stream_packet(serial, Status::Ok, b"data")
            .write(stream)
            .unwrap();
    });
    assert_eq!(read_error(console).kind(), std::io::ErrorKind::InvalidData);
    daemon.join().unwrap();
}
