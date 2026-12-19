//! Every typed call of the client against a daemon that lies: the reply is a valid packet (header
//! of the call that was made) with a payload that is whatever the fuzzer wants. The answer is an
//! `Err` or a value within its bounds, and the connection never panics or allocates by what the
//! payload says it has.

#![no_main]

use std::{
    io::{self, Cursor, Read, Write},
    time::Duration,
};

use libfuzzer_sys::fuzz_target;
use sysdeck_libvirt_rpc::{
    Channel, Connection, DomainRef, Header, Kind, Mode, Packet, Status,
    protocol::{PROGRAM, VERSION, procedure, read, write},
};

/// A daemon that has said everything before the call is made.
struct Said(Cursor<Vec<u8>>);

impl Read for Said {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }
}

impl Write for Said {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Channel for Said {
    fn begin(&mut self, _total: Duration) -> io::Result<()> {
        Ok(())
    }
}

/// The reply to the call number `serial`, which is the `serial`-th of the connection.
fn reply(serial: u32, procedure: i32, status: Status, payload: &[u8]) -> Vec<u8> {
    let header = Header {
        program: PROGRAM,
        version: VERSION,
        procedure,
        kind: Kind::Reply,
        serial,
        status,
    };
    Packet::new(header, payload.to_vec())
        .encode()
        .unwrap_or_default()
}

fn domain() -> DomainRef {
    DomainRef {
        name: "vm".into(),
        uuid: [1; 16],
        id: -1,
    }
}

fn connect(said: Vec<u8>) -> Connection<Said> {
    Connection::new(Said(Cursor::new(said)), Duration::from_secs(1))
}

fuzz_target!(|data: &[u8]| {
    let Some((&[call, flavor], payload)) = data.split_first_chunk::<2>() else {
        return;
    };
    let status = if flavor & 1 == 0 {
        Status::Ok
    } else {
        Status::Error
    };
    let vm = domain();
    let one = |procedure: i32| connect(reply(1, procedure, status, payload));
    match call % 12 {
        0 => {
            if let Ok(list) = one(read::CONNECT_LIST_ALL_DOMAINS).list_all_domains(0, 500) {
                assert!(list.len() <= 500);
            }
        }
        1 => drop(one(read::DOMAIN_LOOKUP_BY_UUID).lookup_domain([1; 16])),
        2 => {
            if let Ok(xml) = one(read::DOMAIN_GET_XML_DESC).domain_xml(&vm, 0, 1 << 20) {
                assert!(xml.len() <= 1 << 20);
            }
        }
        3 => drop(one(read::DOMAIN_GET_AUTOSTART).domain_autostart(&vm)),
        4 => drop(one(read::DOMAIN_IS_PERSISTENT).domain_persistent(&vm)),
        5 => {
            let mut c = one(read::CONNECT_GET_ALL_DOMAIN_STATS);
            if let Ok(records) = c.domain_stats(&[], 0, 0, 500) {
                assert!(records.len() <= 500);
                assert!(records.iter().all(|(_, params)| params.len() <= 4096));
            }
        }
        6 => drop(one(write::DOMAIN_CREATE_WITH_FLAGS).start_domain(&vm)),
        7 => drop(one(write::DOMAIN_SHUTDOWN_FLAGS).shutdown_domain(&vm)),
        8 => drop(one(write::DOMAIN_SET_AUTOSTART).set_autostart(&vm, true)),
        9 => drop(one(write::DOMAIN_OPEN_CONSOLE).open_console(&vm)),
        10 => {
            // The handshake: the list of authentications, then the open, from the two halves.
            let (list, open) = payload.split_at(payload.len() / 2);
            let said = [
                reply(1, procedure::AUTH_LIST, status, list),
                reply(2, procedure::AUTH_POLKIT, status, open),
                reply(3, procedure::CONNECT_OPEN, status, open),
            ]
            .concat();
            drop(connect(said).open("qemu:///system", Mode::ReadWrite));
        }
        _ => {
            // A reply of another call must be refused, and the line is broken afterwards.
            let mut c = connect(reply(flavor.into(), call.into(), status, payload));
            if c.call(read::DOMAIN_GET_AUTOSTART, &[]).is_err() && flavor & 1 == 0 {
                assert!(c.is_broken());
            }
        }
    }
});
