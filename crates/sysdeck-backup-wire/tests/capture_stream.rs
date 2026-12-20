//! The waiting of the driver, against a stream that says what it is scripted to say: an error that
//! is only a turn passing, one that is an interruption, and one that is the end of the connection.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::VecDeque;
use std::io::{self, ErrorKind, Read, Write};
use std::path::Path;
use std::time::Duration;

use sysdeck_backup_snap::{Capture, Copied, CopyFailure, LvmName, Receipt, RunId, Source};
use sysdeck_backup_wire::{CaptureRequest, Dial, Duplex, SocketCapture};

struct Script(VecDeque<io::Result<Vec<u8>>>);

impl Read for Script {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        match self.0.pop_front() {
            Some(Ok(bytes)) => {
                into[..bytes.len()].copy_from_slice(&bytes);
                Ok(bytes.len())
            }
            Some(Err(e)) => Err(e),
            None => Ok(0),
        }
    }
}

impl Write for Script {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Duplex for Script {
    fn finish_writing(&mut self) -> io::Result<()> {
        Ok(())
    }
    fn limit_time(&mut self, _: Duration) -> io::Result<()> {
        Ok(())
    }
}

struct Lend(Option<Script>);

impl Dial for Lend {
    type Stream = Script;
    fn open(&mut self) -> io::Result<Script> {
        self.0.take().ok_or_else(|| io::Error::other("no class"))
    }
}

fn id() -> String {
    "0123456789abcdef".repeat(4)
}

fn reply() -> io::Result<Vec<u8>> {
    Ok(format!("OK snapshot={}\n", id()).into_bytes())
}

fn error(kind: ErrorKind) -> io::Result<Vec<u8>> {
    Err(io::Error::from(kind))
}

/// What the copy gives, and how many times the run was asked whether to go on.
fn copy(
    script: Vec<io::Result<Vec<u8>>>,
    go_on_for: usize,
) -> (Result<Copied, CopyFailure>, usize) {
    let request = CaptureRequest {
        run: RunId::new(1),
        source: Source::lvm(
            &LvmName::new("vg0").unwrap(),
            &LvmName::new("home").unwrap(),
        ),
    };
    let mut capture = SocketCapture::new(
        Lend(Some(Script(script.into()))),
        request,
        Duration::from_millis(10),
        Duration::from_secs(30),
    );
    let mut asked = 0;
    let got = capture.copy(Path::new("/x"), &mut || {
        asked += 1;
        asked <= go_on_for
    });
    (got, asked)
}

#[test]
fn an_interruption_is_read_again_and_a_turn_that_passes_asks_whether_to_go_on() {
    let want = Copied::Snapshot(Receipt::new(&id()).unwrap());
    let (got, _) = copy(vec![error(ErrorKind::Interrupted), reply()], 9);
    assert_eq!(got, Ok(want.clone()));
    let (got, asked) = copy(vec![error(ErrorKind::WouldBlock), reply()], 9);
    assert_eq!((got, asked), (Ok(want.clone()), 2));
    let (got, asked) = copy(vec![error(ErrorKind::TimedOut), reply()], 9);
    assert_eq!((got, asked), (Ok(want), 2));
}

#[test]
fn any_other_error_ends_the_wait_at_once_and_what_follows_is_not_read() {
    for kind in [
        ErrorKind::ConnectionReset,
        ErrorKind::BrokenPipe,
        ErrorKind::PermissionDenied,
    ] {
        let (got, asked) = copy(vec![error(kind), reply()], 9);
        assert_eq!(got, Err(CopyFailure::Failed), "{kind:?}");
        assert_eq!(asked, 1, "only the question before the copy: {kind:?}");
    }
}

#[test]
fn a_reply_in_pieces_is_put_together() {
    let text = reply().unwrap();
    let (first, rest) = text.split_at(10);
    let (got, _) = copy(vec![Ok(first.to_vec()), Ok(rest.to_vec())], 9);
    assert_eq!(got, Ok(Copied::Snapshot(Receipt::new(&id()).unwrap())));
}
