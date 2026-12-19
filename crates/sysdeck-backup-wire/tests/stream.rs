#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::VecDeque;
use std::io::{self, ErrorKind, Read, Write};
use std::time::Duration;

use common::snap_ref;
use sysdeck_backup_snap::*;
use sysdeck_backup_wire::{Class, Connect, Duplex, SocketRunner};

/// A connection that reads out what a test scripted: pieces, and errors in between.
struct Scripted(VecDeque<io::Result<Vec<u8>>>);

impl Read for Scripted {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self.0.pop_front() {
            None => Ok(0),
            Some(Err(error)) => Err(error),
            Some(Ok(piece)) => {
                buf[..piece.len()].copy_from_slice(&piece);
                Ok(piece.len())
            }
        }
    }
}

impl Write for Scripted {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Duplex for Scripted {
    fn finish_writing(&mut self) -> io::Result<()> {
        Ok(())
    }
    fn limit_time(&mut self, _wait: Duration) -> io::Result<()> {
        Ok(())
    }
}

struct Once(Option<Vec<io::Result<Vec<u8>>>>);

impl Connect for Once {
    type Stream = Scripted;
    fn open(&mut self, _class: Class) -> io::Result<Scripted> {
        Ok(Scripted(self.0.take().unwrap_or_default().into()))
    }
}

fn error(kind: ErrorKind) -> io::Result<Vec<u8>> {
    Err(io::Error::from(kind))
}

fn remove_with(script: Vec<io::Result<Vec<u8>>>) -> Result<(), RunnerError> {
    let snap = snap_ref();
    SocketRunner::new(Once(Some(script)), Duration::from_secs(5)).remove(&snap)
}

#[test]
fn an_interrupted_read_is_tried_again_and_the_reply_in_pieces_is_put_together() {
    let script = vec![
        error(ErrorKind::Interrupted),
        Ok(b"O".to_vec()),
        error(ErrorKind::Interrupted),
        Ok(b"K\n".to_vec()),
    ];
    assert_eq!(remove_with(script), Ok(()));
}

#[test]
fn any_other_error_ends_the_call_and_a_wait_that_ran_out_is_a_timeout() {
    for kind in [
        ErrorKind::ConnectionReset,
        ErrorKind::BrokenPipe,
        ErrorKind::PermissionDenied,
    ] {
        assert_eq!(
            remove_with(vec![Ok(b"O".to_vec()), error(kind)]),
            Err(RunnerError::Failed),
            "{kind:?}"
        );
    }
    for kind in [ErrorKind::TimedOut, ErrorKind::WouldBlock] {
        assert_eq!(
            remove_with(vec![error(kind)]),
            Err(RunnerError::TimedOut),
            "{kind:?}"
        );
    }
}
