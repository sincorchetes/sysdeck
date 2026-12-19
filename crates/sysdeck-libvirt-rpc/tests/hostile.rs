//! A peer that lies, rambles or never stops must cost us an `Err`, never a panic or a large
//! allocation.

use std::io::{self, Read};

use sysdeck_libvirt_rpc::{
    Error, Header, Kind, Packet, Status,
    limits::MAX_PACKET_BYTES,
    xdr::{Reader, Writer},
};

fn header() -> Header {
    Header {
        program: 1,
        version: 1,
        procedure: 1,
        kind: Kind::Reply,
        serial: 1,
        status: Status::Ok,
    }
}

struct Generator(u64);

impl Generator {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

struct Counting<R> {
    inner: R,
    taken: usize,
}

impl<R: Read> Read for Counting<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let count = self.inner.read(buf)?;
        self.taken += count;
        Ok(count)
    }
}

#[test]
fn a_stream_without_end_is_read_no_further_than_it_declared() {
    let declared = (MAX_PACKET_BYTES as u32).to_be_bytes();
    let mut stream = Counting {
        inner: (&declared[..]).chain(io::repeat(0)),
        taken: 0,
    };
    let packet = Packet::read(&mut stream).unwrap();
    assert_eq!(packet.payload.len(), MAX_PACKET_BYTES - 28);
    assert_eq!(stream.taken, MAX_PACKET_BYTES);
}

#[test]
fn a_length_above_the_limit_reads_nothing_more() {
    let declared = (MAX_PACKET_BYTES as u32 + 1).to_be_bytes();
    let mut stream = Counting {
        inner: (&declared[..]).chain(io::repeat(0)),
        taken: 0,
    };
    assert!(matches!(
        Packet::read(&mut stream),
        Err(Error::PacketTooLarge(_))
    ));
    assert_eq!(stream.taken, 4);
}

#[test]
fn random_bytes_never_panic() {
    let mut generator = Generator(0x2545_F491_4F6C_DD1D);
    for round in 0..20_000 {
        let len = (generator.next() % 120) as usize;
        let mut bytes: Vec<u8> = (0..len).map(|_| generator.next() as u8).collect();
        if round % 2 == 0 && bytes.len() >= 28 {
            let declared = (bytes.len() as u32).to_be_bytes();
            bytes[..4].copy_from_slice(&declared);
        }
        let _ = Packet::decode(&bytes);
        let _ = Packet::read(&mut bytes.as_slice());
        let mut reader = Reader::new(&bytes);
        let _ = reader.string("text", 64);
        let _ = reader.count("items", 16, 4);
        let _ = reader.optional(|r| r.opaque("blob", 64));
    }
}

#[test]
fn flipping_any_byte_of_a_valid_packet_never_panics() {
    let mut out = Writer::new();
    out.string("name", "vm", 16).unwrap().u32(4).bool(true);
    let valid = Packet::new(header(), out.into_bytes()).encode().unwrap();
    for index in 0..valid.len() {
        for flip in [0x01, 0x80, 0xFF] {
            let mut bytes = valid.clone();
            bytes[index] ^= flip;
            let _ = Packet::decode(&bytes);
            let _ = Packet::read(&mut bytes.as_slice());
        }
    }
}

#[test]
fn every_cut_of_a_valid_packet_is_an_error() {
    let valid = Packet::new(header(), vec![0; 12]).encode().unwrap();
    for end in 0..valid.len() {
        assert!(Packet::decode(&valid[..end]).is_err(), "decode {end}");
        assert!(Packet::read(&mut &valid[..end]).is_err(), "read {end}");
    }
}
