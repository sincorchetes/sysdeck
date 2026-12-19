//! The serial console in the fake daemon: the answer to the call, then the stream of what the
//! guest prints, then what the client types until it says it is done.

use std::os::unix::net::UnixStream;

use sysdeck_libvirt_rpc::{DomainRef, Header, Kind, Packet, Status, protocol::write, xdr::Reader};

use super::fake::{Outcome, Shared, find};

/// What libvirt says for a machine that is not running.
const OPERATION_INVALID: i32 = 55;
const CHUNK: usize = 8 << 10;

/// The answer to `OPEN_CONSOLE`: nothing when it is allowed, or what libvirt would say.
pub fn check(shared: &Shared, args: &mut Reader<'_>) -> Outcome {
    let domain = DomainRef::read(args).unwrap();
    args.optional(|r| r.string("device", 64)).unwrap();
    assert_eq!(args.u32().unwrap(), 0, "the client never sends flags");
    if let Some(code) = *shared.deny.lock().unwrap() {
        return Err((code, "Operation not authorized".to_owned()));
    }
    let world = shared.world.lock().unwrap();
    if !find(&world, domain.uuid)?.raw.is_active() {
        return Err((OPERATION_INVALID, "domain is not running".to_owned()));
    }
    Ok(Vec::new())
}

fn stream_header(call: &Packet, status: Status) -> Header {
    Header {
        kind: Kind::Stream,
        status,
        procedure: write::DOMAIN_OPEN_CONSOLE,
        ..call.header
    }
}

/// After the answer: what the guest printed, the end of the stream, and then what the client types.
pub fn stream(stream: &mut UnixStream, shared: &Shared, call: &Packet) {
    let uuid = DomainRef::read(&mut Reader::new(&call.payload))
        .unwrap()
        .uuid;
    let printed = {
        let world = shared.world.lock().unwrap();
        find(&world, uuid)
            .map(|d| d.console.clone())
            .unwrap_or_default()
    };
    for chunk in printed.chunks(CHUNK) {
        let sent = Packet::new(stream_header(call, Status::Continue), chunk.to_vec()).write(stream);
        if sent.is_err() {
            return;
        }
    }
    if Packet::new(stream_header(call, Status::Ok), Vec::new())
        .write(stream)
        .is_err()
    {
        return;
    }
    while let Ok(packet) = Packet::read(stream) {
        let typed = packet.header.kind == Kind::Stream && packet.header.status == Status::Continue;
        if !typed {
            break;
        }
        shared
            .console_in
            .lock()
            .unwrap()
            .extend_from_slice(&packet.payload);
    }
}
