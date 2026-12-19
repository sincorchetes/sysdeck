use std::{cell::RefCell, io::Cursor, rc::Rc};

use super::*;
use crate::{error::Error, packet::Packet, protocol::PROGRAM};

const BUDGET: Duration = Duration::from_secs(3);

struct Mem {
    input: Cursor<Vec<u8>>,
    sent: Rc<RefCell<Vec<u8>>>,
    budgets: Vec<Duration>,
}

impl Read for Mem {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.input.read(buf)
    }
}

impl Write for Mem {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.sent.borrow_mut().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Channel for Mem {
    fn begin(&mut self, total: Duration) -> io::Result<()> {
        self.budgets.push(total);
        Ok(())
    }
}

fn packet(kind: Kind, status: Status, serial: u32, procedure: i32, payload: &[u8]) -> Vec<u8> {
    let header = Header {
        program: PROGRAM,
        version: 1,
        procedure,
        kind,
        serial,
        status,
    };
    Packet::new(header, payload.to_vec()).encode().unwrap()
}

fn reply(serial: u32, procedure: i32, payload: &[u8]) -> Vec<u8> {
    packet(Kind::Reply, Status::Ok, serial, procedure, payload)
}

fn auth_list(types: &[u32]) -> Vec<u8> {
    let mut out = Writer::new();
    out.u32(types.len() as u32);
    types.iter().for_each(|t| {
        out.u32(*t);
    });
    out.into_bytes()
}

fn connection(input: Vec<Vec<u8>>) -> Connection<Mem> {
    let mem = Mem {
        input: Cursor::new(input.concat()),
        sent: Rc::default(),
        budgets: vec![],
    };
    Connection::new(mem, BUDGET)
}

fn sent(connection: &Connection<Mem>) -> Vec<Packet> {
    let written = connection.channel.sent.borrow().clone();
    let mut bytes = written.as_slice();
    let mut packets = vec![];
    while !bytes.is_empty() {
        packets.push(Packet::read(&mut bytes).unwrap());
    }
    packets
}

#[test]
fn without_authentication_it_asks_what_is_needed_and_opens() {
    let mut c = connection(vec![reply(1, 66, &auth_list(&[0])), reply(2, 1, &[])]);
    assert_eq!(c.open("qemu:///system", Mode::ReadWrite), Ok(()));
    let calls = sent(&c);
    assert_eq!(calls.len(), 2);
    assert_eq!((calls[0].header.procedure, calls[0].header.serial), (66, 1));
    assert_eq!((calls[1].header.procedure, calls[1].header.serial), (1, 2));
    assert_eq!(calls[0].header.kind, Kind::Call);
    assert_eq!(calls[0].header.program, PROGRAM);
    let mut args = Writer::new();
    args.u32(1)
        .string("uri", "qemu:///system", 64)
        .unwrap()
        .u32(0);
    assert_eq!(calls[1].payload, args.into_bytes());
    assert_eq!(c.channel.budgets, [BUDGET, BUDGET]);
}

#[test]
fn a_read_only_connection_says_so() {
    let mut c = connection(vec![reply(1, 66, &auth_list(&[0])), reply(2, 1, &[])]);
    c.open("qemu:///system", Mode::ReadOnly).unwrap();
    assert_eq!(
        &sent(&c)[1].payload[sent(&c)[1].payload.len() - 4..],
        &[0, 0, 0, 1]
    );
}

#[test]
fn polkit_is_done_when_it_is_what_the_daemon_wants() {
    let mut c = connection(vec![
        reply(1, 66, &auth_list(&[1, 2])),
        reply(2, 70, &[0, 0, 0, 1]),
        reply(3, 1, &[]),
    ]);
    assert_eq!(c.open("qemu:///system", Mode::ReadWrite), Ok(()));
    let procedures: Vec<i32> = sent(&c).iter().map(|p| p.header.procedure).collect();
    assert_eq!(procedures, [66, 70, 1]);
}

#[test]
fn any_other_authentication_fails_closed_and_sends_nothing_more() {
    let mut c = connection(vec![reply(1, 66, &auth_list(&[1, 9]))]);
    assert_eq!(
        c.open("qemu:///system", Mode::ReadWrite),
        Err(ClientError::UnsupportedAuth(vec![1, 9]))
    );
    assert_eq!(sent(&c).len(), 1);
    let mut empty = connection(vec![reply(1, 66, &auth_list(&[]))]);
    assert_eq!(
        empty.open("qemu:///system", Mode::ReadWrite),
        Err(ClientError::UnsupportedAuth(vec![]))
    );
}

#[test]
fn a_list_of_authentications_is_bounded() {
    let mut c = connection(vec![reply(1, 66, &auth_list(&[0; 21]))]);
    assert!(matches!(
        c.open("qemu:///system", Mode::ReadWrite),
        Err(ClientError::Codec(Error::TooLong { max: 20, .. }))
    ));
    let mut c = connection(vec![reply(1, 66, &[auth_list(&[0]), vec![0; 4]].concat())]);
    assert_eq!(
        c.open("qemu:///system", Mode::ReadWrite),
        Err(ClientError::Codec(Error::TrailingBytes(4)))
    );
}

#[test]
fn polkit_answers_and_the_open_answer_have_the_size_they_have() {
    let mut c = connection(vec![reply(1, 66, &auth_list(&[2])), reply(2, 70, &[])]);
    assert_eq!(
        c.open("u", Mode::ReadWrite),
        Err(ClientError::Codec(Error::Truncated))
    );
    let mut c = connection(vec![reply(1, 66, &auth_list(&[0])), reply(2, 1, &[0; 4])]);
    assert_eq!(
        c.open("u", Mode::ReadWrite),
        Err(ClientError::Codec(Error::TrailingBytes(4)))
    );
}

#[test]
fn a_refusal_of_the_daemon_is_an_answer_and_the_connection_goes_on() {
    let mut text = Writer::new();
    text.i32(38)
        .i32(7)
        .u32(1)
        .string("t", "no\naccess", 64)
        .unwrap();
    text.i32(2).u32(0).u32(0).u32(0).u32(0).i32(0).i32(0).u32(0);
    let mut c = connection(vec![
        packet(Kind::Reply, Status::Error, 1, 5, &text.into_bytes()),
        reply(2, 5, &[1, 2, 3, 4]),
    ]);
    assert_eq!(
        c.call(5, &[]),
        Err(ClientError::Remote(RemoteError {
            code: 38,
            domain: 7,
            message: "no?access".into()
        }))
    );
    assert_eq!(c.call(5, &[]), Ok(vec![1, 2, 3, 4]));
}

#[test]
fn what_is_not_the_reply_to_the_call_breaks_the_connection() {
    let cases = [
        (reply(9, 5, &[]), "a reply with another serial"),
        (reply(1, 6, &[]), "a reply to another procedure"),
        (packet(Kind::Event, Status::Ok, 1, 5, &[]), "an event"),
        (
            packet(Kind::Call, Status::Ok, 1, 5, &[]),
            "a call from the daemon",
        ),
        (packet(Kind::Stream, Status::Ok, 1, 5, &[]), "a stream"),
        (
            packet(Kind::Reply, Status::Continue, 1, 5, &[]),
            "a stream that continues",
        ),
    ];
    for (bytes, what) in cases {
        let mut c = connection(vec![bytes, reply(2, 5, &[])]);
        assert_eq!(c.call(5, &[]), Err(ClientError::Unexpected(what)), "{what}");
        assert_eq!(c.call(5, &[]), Err(ClientError::Closed), "{what}");
        assert_eq!(sent(&c).len(), 1, "nothing is sent on a broken connection");
    }
}

#[test]
fn another_program_or_version_is_not_ours() {
    for (program, version) in [(0x6b65_6570, 1), (PROGRAM, 2)] {
        let header = Header {
            program,
            version,
            procedure: 5,
            kind: Kind::Reply,
            serial: 1,
            status: Status::Ok,
        };
        let bytes = Packet::new(header, vec![]).encode().unwrap();
        let mut c = connection(vec![bytes]);
        assert_eq!(
            c.call(5, &[]),
            Err(ClientError::Unexpected("another program"))
        );
    }
}

#[test]
fn a_daemon_that_hangs_up_is_an_error_and_not_a_loop() {
    let mut c = connection(vec![]);
    assert_eq!(c.call(5, &[]), Err(ClientError::Codec(Error::Truncated)));
    assert_eq!(c.call(5, &[]), Err(ClientError::Closed));
    let half = reply(1, 5, &[0; 8]);
    let mut c = connection(vec![half[..half.len() - 3].to_vec()]);
    assert_eq!(c.call(5, &[]), Err(ClientError::Codec(Error::Truncated)));
}

#[test]
fn the_serial_counts_up_and_wraps() {
    let mut c = connection(vec![reply(0, 5, &[])]);
    c.serial = u32::MAX;
    assert_eq!(c.call(5, &[]), Ok(vec![]));
    assert_eq!(c.serial, 0);
}

#[test]
fn closing_says_goodbye_even_when_the_answer_is_missing() {
    let c = connection(vec![]);
    let log = c.channel.sent.clone();
    c.close();
    let bytes = log.borrow().clone();
    let goodbye = Packet::read(&mut bytes.as_slice()).unwrap();
    assert_eq!(
        (goodbye.header.procedure, goodbye.header.kind),
        (2, Kind::Call)
    );
}
