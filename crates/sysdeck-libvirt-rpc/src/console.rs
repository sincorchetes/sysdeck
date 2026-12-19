//! The stream of a serial console, as two byte streams over the connection that opened it. The
//! connection is dedicated to it: it carries nothing else, so the calls of the main connection
//! keep their one-call-in-flight contract. Everything the daemon sends is bounded and checked; what
//! the guest prints is raw bytes that the reader gives as they are and the consumer must filter
//! (`docs/design/terminal.md`).

use std::{
    io::{self, Read, Write},
    net::Shutdown,
    os::unix::net::UnixStream,
    time::Duration,
};

use crate::{
    error::Error,
    packet::{Header, Kind, Packet, Status},
    protocol::{PROGRAM, VERSION, write},
    remote_error::RemoteError,
};

/// The most one packet of the stream may carry: the size libvirt itself cuts its chunks to.
pub const MAX_CHUNK_BYTES: usize = 256 << 10;
/// What is typed is sent in packets of this size at most.
const WRITE_CHUNK_BYTES: usize = 16 << 10;
/// How long a write may wait for a daemon that does not read. A guest that does not read its
/// console must not hold the program that types to it.
const WRITE_BUDGET: Duration = Duration::from_secs(5);
/// How long saying goodbye may take when the console is closed.
const CLOSE_BUDGET: Duration = Duration::from_secs(1);

/// Splits the connection that opened the console into where to type and what the guest prints.
/// `serial` is the one of the call that opened it: every packet of the stream carries it.
pub fn split(stream: UnixStream, serial: u32) -> io::Result<(ConsoleWriter, ConsoleReader)> {
    // A console is interactive and may be silent for hours: reads wait; writes do not.
    stream.set_read_timeout(None)?;
    stream.set_write_timeout(Some(WRITE_BUDGET))?;
    let reader = stream.try_clone()?;
    Ok((
        ConsoleWriter { stream, serial },
        ConsoleReader {
            stream: reader,
            serial,
            pending: Vec::new(),
            at: 0,
            done: false,
        },
    ))
}

fn header(serial: u32, status: Status) -> Header {
    Header {
        program: PROGRAM,
        version: VERSION,
        procedure: write::DOMAIN_OPEN_CONSOLE,
        kind: Kind::Stream,
        serial,
        status,
    }
}

fn io_error(error: Error) -> io::Error {
    match error {
        Error::Io(kind) => kind.into(),
        other => io::Error::new(io::ErrorKind::InvalidData, other),
    }
}

/// What the guest prints. It ends (reads 0) when the daemon says the stream is complete, hangs
/// up, or the console is closed from this side.
pub struct ConsoleReader {
    stream: UnixStream,
    serial: u32,
    pending: Vec<u8>,
    at: usize,
    done: bool,
}

impl ConsoleReader {
    /// The next packet of the stream: `Some(bytes)`, or `None` when the stream is over.
    fn next_chunk(&mut self) -> io::Result<Option<Vec<u8>>> {
        let packet = match Packet::read(&mut self.stream) {
            Ok(packet) => packet,
            Err(Error::Closed) => return Ok(None),
            Err(error) => return Err(io_error(error)),
        };
        let wrong = |what: &str| io::Error::new(io::ErrorKind::InvalidData, what.to_owned());
        let h = packet.header;
        if h.kind != Kind::Stream
            || h.program != PROGRAM
            || h.version != VERSION
            || h.procedure != write::DOMAIN_OPEN_CONSOLE
            || h.serial != self.serial
        {
            return Err(wrong("a packet that is not of the stream of the console"));
        }
        match h.status {
            Status::Continue if packet.payload.len() <= MAX_CHUNK_BYTES => Ok(Some(packet.payload)),
            Status::Continue => Err(wrong("a chunk of the console larger than the limit")),
            Status::Ok if packet.payload.is_empty() => Ok(None),
            Status::Ok => Err(wrong("the end of the console carries data")),
            Status::Error => {
                let text = RemoteError::decode(&packet.payload)
                    .map_or_else(|_| "the console failed".to_owned(), |error| error.message);
                Err(io::Error::other(text))
            }
        }
    }
}

impl Read for ConsoleReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        while self.at >= self.pending.len() {
            if self.done {
                return Ok(0);
            }
            match self.next_chunk() {
                Ok(Some(chunk)) => (self.pending, self.at) = (chunk, 0),
                Ok(None) => {
                    self.done = true;
                    return Ok(0);
                }
                Err(error) => {
                    self.done = true;
                    return Err(error);
                }
            }
        }
        let rest = self.pending.get(self.at..).unwrap_or_default();
        let count = rest.len().min(buf.len());
        buf[..count].copy_from_slice(&rest[..count]);
        self.at += count;
        Ok(count)
    }
}

/// What is typed to the guest. Dropping it ends the console: the stream is finished, and the
/// socket is shut down, which also ends the reading side.
pub struct ConsoleWriter {
    stream: UnixStream,
    serial: u32,
}

impl Write for ConsoleWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let chunk = &buf[..buf.len().min(WRITE_CHUNK_BYTES)];
        if chunk.is_empty() {
            return Ok(0);
        }
        Packet::new(header(self.serial, Status::Continue), chunk.to_vec())
            .write(&mut self.stream)
            .map_err(io_error)?;
        Ok(chunk.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for ConsoleWriter {
    fn drop(&mut self) {
        // Best effort, and quickly: the daemon is told the stream is complete, and the socket is
        // shut down so that nothing waits on it any more, a reader blocked on it included.
        let _ = self.stream.set_write_timeout(Some(CLOSE_BUDGET));
        let _ = Packet::new(header(self.serial, Status::Ok), Vec::new()).write(&mut self.stream);
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}
