use std::io;

use super::*;

fn header() -> Header {
    Header {
        program: 0x2000_8086,
        version: 1,
        procedure: 66,
        kind: Kind::Call,
        serial: 7,
        status: Status::Ok,
    }
}

fn packet(payload: &[u8]) -> Packet {
    Packet::new(header(), payload.to_vec())
}

#[test]
fn a_packet_round_trips_through_memory_and_a_stream() {
    let sent = packet(&[1, 2, 3, 4]);
    let bytes = sent.encode().unwrap();
    assert_eq!(bytes.len(), 4 + 24 + 4);
    assert_eq!(&bytes[..4], &32u32.to_be_bytes());
    assert_eq!(Packet::decode(&bytes).unwrap(), sent);
    assert_eq!(Packet::read(&mut bytes.as_slice()).unwrap(), sent);
    let mut written = Vec::new();
    sent.write(&mut written).unwrap();
    assert_eq!(written, bytes);
}

#[test]
fn the_header_is_six_words_in_order() {
    let bytes = packet(&[]).encode().unwrap();
    let words: Vec<u32> = bytes
        .chunks(4)
        .map(|w| u32::from_be_bytes(w.try_into().unwrap()))
        .collect();
    assert_eq!(words, [28, 0x2000_8086, 1, 66, 0, 7, 0]);
}

#[test]
fn every_kind_and_status_round_trips() {
    for kind in [Kind::Call, Kind::Reply, Kind::Event, Kind::Stream] {
        for status in [Status::Ok, Status::Error, Status::Continue] {
            let sent = Packet::new(
                Header {
                    kind,
                    status,
                    ..header()
                },
                vec![],
            );
            assert_eq!(Packet::decode(&sent.encode().unwrap()).unwrap(), sent);
        }
    }
}

#[test]
fn a_length_outside_the_bounds_is_refused_before_the_body() {
    assert_eq!(check_length(27), Err(Error::PacketTooShort(27)));
    assert_eq!(check_length(28), Ok(28));
    assert_eq!(check_length(MAX_PACKET_BYTES as u32), Ok(MAX_PACKET_BYTES));
    assert_eq!(
        check_length(MAX_PACKET_BYTES as u32 + 1),
        Err(Error::PacketTooLarge(MAX_PACKET_BYTES as u32 + 1))
    );
    assert_eq!(
        Packet::read(&mut &u32::MAX.to_be_bytes()[..]),
        Err(Error::PacketTooLarge(u32::MAX))
    );
}

#[test]
fn a_payload_too_large_to_send_is_an_error() {
    let big = packet(&vec![0; MAX_PACKET_BYTES - 28]);
    assert_eq!(big.encode().unwrap().len(), MAX_PACKET_BYTES);
    let bigger = packet(&vec![0; MAX_PACKET_BYTES - 27]);
    assert!(matches!(bigger.encode(), Err(Error::PacketTooLarge(_))));
}

#[test]
fn a_memory_frame_must_be_exactly_one_packet() {
    let bytes = packet(&[0; 8]).encode().unwrap();
    assert_eq!(
        Packet::decode(&bytes[..bytes.len() - 1]),
        Err(Error::Truncated)
    );
    assert_eq!(Packet::decode(&bytes[..3]), Err(Error::Truncated));
    let mut longer = bytes.clone();
    longer.extend_from_slice(&[0, 0]);
    assert_eq!(Packet::decode(&longer), Err(Error::TrailingBytes(2)));
}

#[test]
fn a_stream_that_ends_inside_a_packet_is_truncated() {
    let bytes = packet(&[0; 8]).encode().unwrap();
    assert_eq!(
        Packet::read(&mut &bytes[..bytes.len() - 1]),
        Err(Error::Truncated)
    );
    assert_eq!(Packet::read(&mut &bytes[..2]), Err(Error::Truncated));
    assert_eq!(Packet::read(&mut io::empty()), Err(Error::Closed));
}

#[test]
fn packets_that_pass_descriptors_or_are_unknown_are_refused() {
    for (kind, expected) in [
        (4, Error::FileDescriptors),
        (5, Error::FileDescriptors),
        (9, Error::UnknownKind(9)),
        (-1, Error::UnknownKind(-1)),
    ] {
        let mut bytes = packet(&[]).encode().unwrap();
        bytes[16..20].copy_from_slice(&i32::to_be_bytes(kind));
        assert_eq!(Packet::decode(&bytes), Err(expected));
    }
    let mut bytes = packet(&[]).encode().unwrap();
    bytes[24..28].copy_from_slice(&3i32.to_be_bytes());
    assert_eq!(Packet::decode(&bytes), Err(Error::UnknownStatus(3)));
}

#[test]
fn a_failing_socket_is_an_io_error() {
    struct Broken;
    impl io::Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::ErrorKind::ConnectionReset.into())
        }
    }
    impl io::Write for Broken {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    assert_eq!(
        Packet::read(&mut Broken),
        Err(Error::Io(io::ErrorKind::ConnectionReset))
    );
    assert_eq!(
        packet(&[]).write(&mut Broken),
        Err(Error::Io(io::ErrorKind::BrokenPipe))
    );
}

#[test]
fn a_read_that_is_interrupted_is_tried_again() {
    struct Interrupts<'a> {
        rest: &'a [u8],
        told: bool,
    }
    impl io::Read for Interrupts<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if !std::mem::replace(&mut self.told, true) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            io::Read::read(&mut self.rest, buf)
        }
    }
    let sent = packet(&[1, 2, 3, 4]);
    let bytes = sent.encode().unwrap();
    let mut stream = Interrupts {
        rest: &bytes,
        told: false,
    };
    assert_eq!(Packet::read(&mut stream), Ok(sent));
}
