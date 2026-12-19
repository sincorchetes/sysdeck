//! What the daemon says in the stream of a console: raw bytes, or packets of the stream with
//! whatever payload. The reader ends with an error or the end, and gives no more than was sent.

#![no_main]

use std::{
    io::{Read, Write},
    net::Shutdown,
    os::unix::net::UnixStream,
};

use libfuzzer_sys::fuzz_target;
use sysdeck_libvirt_rpc::{
    Header, Kind, Packet, Status,
    console::{MAX_CHUNK_BYTES, split},
    protocol::{PROGRAM, VERSION, write},
};

const SERIAL: u32 = 7;

fuzz_target!(|data: &[u8]| {
    let Some((&mode, rest)) = data.split_first() else {
        return;
    };
    let sent: Vec<u8> = if mode & 1 == 0 {
        rest.to_vec()
    } else {
        // Framed as the stream of this console, so that the checks after the header are reached.
        let status = match (mode >> 1) & 3 {
            0 => Status::Continue,
            1 => Status::Ok,
            _ => Status::Error,
        };
        let header = Header {
            program: PROGRAM,
            version: VERSION,
            procedure: write::DOMAIN_OPEN_CONSOLE,
            kind: Kind::Stream,
            serial: SERIAL,
            status,
        };
        Packet::new(header, rest.to_vec())
            .encode()
            .unwrap_or_default()
    };
    let Ok((mut daemon, ours)) = UnixStream::pair() else {
        return;
    };
    let Ok((_typing, printed)) = split(ours, SERIAL) else {
        return;
    };
    // The socket holds a few hundred KiB; what does not fit is not sent.
    let _ = daemon.set_nonblocking(true);
    let _ = daemon.write_all(&sent);
    let _ = daemon.shutdown(Shutdown::Write);
    let mut got = Vec::new();
    let _ = printed.take(1 << 23).read_to_end(&mut got);
    assert!(got.len() <= sent.len().max(MAX_CHUNK_BYTES));
});
