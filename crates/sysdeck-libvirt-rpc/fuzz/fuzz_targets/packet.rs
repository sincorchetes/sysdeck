//! A packet from the socket, whole or as a stream: an `Err` or a packet within the bounds, and
//! the one thing that never happens is a panic or an allocation above the bound of a packet.

#![no_main]

use libfuzzer_sys::fuzz_target;
use sysdeck_libvirt_rpc::{Packet, limits::MAX_PACKET_BYTES};

fuzz_target!(|data: &[u8]| {
    if let Ok(packet) = Packet::decode(data) {
        assert!(packet.payload.len() + 28 <= MAX_PACKET_BYTES);
        // What was decoded encodes again to the same bytes.
        assert_eq!(packet.encode().ok().as_deref(), Some(data));
    }
    let mut stream = data;
    if let Ok(packet) = Packet::read(&mut stream) {
        assert!(packet.payload.len() + 28 <= MAX_PACKET_BYTES);
    }
});
