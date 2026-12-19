#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::Read;

use common::*;
use sysdeck_backup_snap::*;
use sysdeck_backup_wire::{Beginning, CycleRequest, Refusal, WireError, end_line, read_line};

fn request() -> CycleRequest {
    CycleRequest {
        vg: name("vg0"),
        lv: name("data"),
    }
}

#[test]
fn the_request_is_one_line_that_reads_back_as_itself() {
    assert_eq!(request().encode(), "cycle vg=vg0 lv=data\n");
    assert_eq!(
        CycleRequest::decode("cycle vg=vg0 lv=data").unwrap(),
        request()
    );
}

#[test]
fn a_line_that_is_not_exactly_a_request_is_refused() {
    for bad in [
        "",
        "cycle",
        "cycle vg=vg0",
        "cycle lv=data vg=vg0",
        "cycle vg=vg0 lv=data x=1",
        "cycle vg=vg0 lv=data vg=vg0",
        "cycle  vg=vg0 lv=data",
        " cycle vg=vg0 lv=data",
        "cycle vg=vg0 lv=data ",
        "CYCLE vg=vg0 lv=data",
        "run vg=vg0 lv=data",
        "cycle vg=-vg lv=data",
        "cycle vg=vg0 lv=a/b",
        "cycle vg=vg0 lv=",
        "cycle vg=vg0 lv=d=ata",
    ] {
        assert!(CycleRequest::decode(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn the_beginning_of_a_run_is_its_id_or_the_reason_it_did_not() {
    let began = Beginning::Began(RunId::new(0xab));
    assert_eq!(began.encode(), "OK run=00000000000000ab\n");
    assert_eq!(Beginning::decode("OK run=00000000000000ab").unwrap(), began);
    for (why, text) in [
        (Refusal::Refused, "ERR refused"),
        (Refusal::Busy, "ERR busy"),
        (Refusal::Failed, "ERR failed"),
    ] {
        assert_eq!(Beginning::Not(why).encode(), format!("{text}\n"));
        assert_eq!(Beginning::decode(text).unwrap(), Beginning::Not(why));
    }
    for bad in [
        "",
        "OK",
        "OK run=",
        "OK run=ab",
        "OK run=00000000000000AB",
        "OK run=00000000000000ab x=1",
        "OK id=00000000000000ab",
        "ok run=00000000000000ab",
        "ERR",
        "ERR whatever",
        "ERR  busy",
        "ERR busy x",
    ] {
        assert!(Beginning::decode(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn the_last_line_says_how_the_run_ended_and_whether_it_copied() {
    let id = "ab".repeat(32);
    let receipt = Copied::Snapshot(Receipt::new(&id).unwrap());
    let nothing = Copied::Nothing;
    assert_eq!(end_line(State::Done, &nothing), "END state=done copied=0\n");
    assert_eq!(
        end_line(State::Done, &receipt),
        format!("END state=done copied=1 snapshot={id}\n")
    );
    for (end, word) in [(State::Aborted, "aborted"), (State::Dirty, "dirty")] {
        assert_eq!(
            end_line(end, &nothing),
            format!("END state={word} copied=0\n")
        );
        assert_eq!(
            end_line(end, &receipt),
            format!("END state={word} copied=0\n"),
            "a run that did not end well never says it copied"
        );
    }
    assert_eq!(
        end_line(State::Copying, &receipt),
        "END state=dirty copied=0\n",
        "a run that did not end is not done"
    );
}

#[test]
fn one_line_is_read_up_to_its_end_and_not_a_byte_past_it() {
    let mut input = &b"cycle vg=vg0 lv=data\nsomething else\n"[..];
    assert_eq!(read_line(&mut input).unwrap(), "cycle vg=vg0 lv=data");
    let mut rest = String::new();
    input.read_to_string(&mut rest).unwrap();
    assert_eq!(rest, "something else\n", "what comes next is left alone");
    assert_eq!(read_line(&b"\n"[..]).unwrap(), "");
}

#[test]
fn a_line_without_an_end_or_too_long_or_not_text_is_an_error() {
    assert_eq!(read_line(&b"cycle"[..]), Err(WireError::Trailing));
    assert_eq!(read_line(&b""[..]), Err(WireError::Trailing));
    let at_cap = [vec![b'a'; 1024], b"\n".to_vec()].concat();
    assert_eq!(read_line(&at_cap[..]).unwrap().len(), 1024);
    let over = [vec![b'a'; 1025], b"\n".to_vec()].concat();
    assert_eq!(read_line(&over[..]), Err(WireError::TooLong));
    assert_eq!(
        read_line(&[0xff, b'\n'][..]),
        Err(WireError::Malformed("text"))
    );
}

#[test]
fn an_interrupted_read_is_tried_again_and_any_other_error_ends_the_line() {
    use std::io::{self, ErrorKind};
    struct Script(Vec<io::Result<u8>>);
    impl Read for Script {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            match self.0.pop() {
                None => Ok(0),
                Some(Err(error)) => Err(error),
                Some(Ok(byte)) => {
                    buf[0] = byte;
                    Ok(1)
                }
            }
        }
    }
    // Popped from the end: 'a', an interruption, 'b', the end of the line.
    let ok = vec![
        Ok(b'\n'),
        Ok(b'b'),
        Err(io::Error::from(ErrorKind::Interrupted)),
        Ok(b'a'),
    ];
    assert_eq!(read_line(Script(ok)).unwrap(), "ab");
    let broken = vec![
        Ok(b'\n'),
        Err(io::Error::from(ErrorKind::ConnectionReset)),
        Ok(b'a'),
    ];
    assert_eq!(
        read_line(Script(broken)),
        Err(WireError::Malformed("the request could not be read"))
    );
}
