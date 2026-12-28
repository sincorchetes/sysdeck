//! The driver's side of the capture socket: a [`Capture`] that asks the class and waits. It waits
//! in short turns so that it can ask `go_on` between them (the space of the snapshot is watched
//! meanwhile), and **closing the connection is how it cancels**: it never sends anything after the
//! request, so for the class a byte, an end or an error on the connection all mean "stop".

use std::io::{self, ErrorKind, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sysdeck_backup_snap::{Capture, Copied, CopyFailure};

use crate::{
    capture::{CaptureReply, CaptureRequest},
    duplex::Duplex,
    fields::MAX_LINE,
    probe::{PROBE, Reach},
};

/// How the client reaches the class: one connection for each copy.
pub trait Dial {
    type Stream: Duplex;
    fn open(&mut self) -> io::Result<Self::Stream>;
}

pub struct UnixDial(PathBuf);

impl UnixDial {
    pub fn new(socket: impl Into<PathBuf>) -> Self {
        Self(socket.into())
    }
}

impl Dial for UnixDial {
    type Stream = UnixStream;

    fn open(&mut self) -> io::Result<UnixStream> {
        UnixStream::connect(&self.0)
    }
}

pub struct SocketCapture<D> {
    dial: D,
    request: CaptureRequest,
    /// How long one wait lasts before `go_on` is asked.
    turn: Duration,
    /// The whole of the copy; past it the copy is given up as failed.
    limit: Duration,
}

impl<D: Dial> SocketCapture<D> {
    pub fn new(dial: D, request: CaptureRequest, turn: Duration, limit: Duration) -> Self {
        Self {
            dial,
            request,
            turn,
            limit,
        }
    }
}

/// The one line of the reply, waiting in turns.
fn reply_line(
    stream: &mut impl Duplex,
    turn: Duration,
    limit: Duration,
    go_on: &mut dyn FnMut() -> bool,
) -> Result<String, CopyFailure> {
    stream.limit_time(turn).map_err(|_| CopyFailure::Failed)?;
    let (started, mut bytes, mut chunk) = (Instant::now(), Vec::new(), [0u8; 256]);
    while !bytes.ends_with(b"\n") {
        match stream.read(&mut chunk) {
            Ok(0) => return Err(CopyFailure::Failed),
            // A read that says more than it was given room for is not a reply.
            Ok(read) => bytes.extend_from_slice(chunk.get(..read).ok_or(CopyFailure::Failed)?),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                if !go_on() {
                    return Err(CopyFailure::Stopped);
                }
                if started.elapsed() >= limit {
                    return Err(CopyFailure::Failed);
                }
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(_) => return Err(CopyFailure::Failed),
        }
        if bytes.len() > MAX_LINE + 1 {
            return Err(CopyFailure::Failed);
        }
    }
    String::from_utf8(bytes).map_err(|_| CopyFailure::Failed)
}

impl<D: Dial> Capture for SocketCapture<D> {
    /// `from` is not sent: the class knows where the snapshot is mounted from the run.
    fn copy(
        &mut self,
        _from: &Path,
        go_on: &mut dyn FnMut() -> bool,
    ) -> Result<Copied, CopyFailure> {
        if !go_on() {
            return Err(CopyFailure::Stopped);
        }
        let mut stream = self.dial.open().map_err(|_| CopyFailure::Failed)?;
        stream
            .limit_time(self.turn)
            .map_err(|_| CopyFailure::Failed)?;
        stream
            .write_all(self.request.encode().as_bytes())
            .map_err(|_| CopyFailure::Failed)?;
        let line = reply_line(&mut stream, self.turn, self.limit, go_on)?;
        let text = line.strip_suffix('\n').filter(|t| !t.contains('\n'));
        match text.map(CaptureReply::decode) {
            Some(Ok(CaptureReply::Copied(receipt))) => Ok(Copied::Snapshot(receipt)),
            Some(Ok(CaptureReply::Failed(why))) => Err(why),
            _ => Err(CopyFailure::Failed),
        }
    }
}

/// Asks the class whether the destination is there. One short question and one short answer, so the
/// whole of `wait` is for both; the answer is checked as strictly as everything that crosses.
pub fn probe(dial: &mut impl Dial, wait: Duration) -> Result<Reach, CopyFailure> {
    let mut stream = dial.open().map_err(|_| CopyFailure::Failed)?;
    stream.limit_time(wait).map_err(|_| CopyFailure::Failed)?;
    stream
        .write_all(format!("{PROBE}\n").as_bytes())
        .map_err(|_| CopyFailure::Failed)?;
    let line = reply_line(&mut stream, wait, wait, &mut || true)?;
    let text = line.strip_suffix('\n').filter(|t| !t.contains('\n'));
    match text.map(Reach::decode) {
        Some(Ok(answer)) => answer,
        _ => Err(CopyFailure::Failed),
    }
}
