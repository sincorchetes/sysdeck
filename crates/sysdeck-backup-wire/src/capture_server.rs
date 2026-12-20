//! The class's side of the capture socket: read the one request, copy, say how it went. While
//! it copies, a second thread watches the connection: the driver never sends anything after its
//! request, so anything that arrives, or the end of the connection, is the driver cancelling,
//! and `on_hangup` runs (the program makes it end the process, which is the only way to stop the
//! library in the middle of a copy; a killed copy leaves no snapshot).

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread;

use sysdeck_backup_snap::{CopyFailure, Receipt};

use crate::{
    capture::{CaptureReply, CaptureRequest},
    cycle::read_line,
    probe::{PROBE, Reach},
    server::Served,
};

/// What the class does with a request that passed the wire.
pub trait Copier {
    fn copy(&mut self, request: &CaptureRequest) -> Result<Receipt, CopyFailure>;

    /// Whether the destination is there, for the schedule to ask before a snapshot is made.
    fn probe(&mut self) -> Result<Reach, CopyFailure>;
}

fn say(mut stream: &UnixStream, reply: &CaptureReply) -> io::Result<()> {
    stream.write_all(reply.encode().as_bytes())
}

/// One connection. The caller has set the time that the request has to arrive in; it is cleared
/// here, because the copy is long and the driver says nothing while it waits.
pub fn serve_capture(
    stream: &UnixStream,
    copier: &mut impl Copier,
    on_hangup: impl FnOnce() + Send + 'static,
) -> io::Result<Served> {
    let line = read_line(stream);
    if line.as_deref() == Ok(PROBE) {
        let answer = copier.probe();
        (&*stream).write_all(Reach::encode(&answer).as_bytes())?;
        return Ok(Served::Done("probe"));
    }
    let request = match line.and_then(|line| CaptureRequest::decode(&line)) {
        Ok(request) => request,
        Err(why) => {
            say(stream, &CaptureReply::Failed(CopyFailure::Refused))?;
            return Ok(Served::Refused(why));
        }
    };
    stream.set_read_timeout(None)?;
    let finished = Arc::new(AtomicBool::new(false));
    let (mut watched, seen) = (stream.try_clone()?, Arc::clone(&finished));
    thread::spawn(move || {
        let _ = watched.read(&mut [0u8; 1]);
        if !seen.load(Ordering::SeqCst) {
            on_hangup();
        }
    });
    let reply = match copier.copy(&request) {
        Ok(receipt) => CaptureReply::Copied(receipt),
        Err(why) => CaptureReply::Failed(why),
    };
    finished.store(true, Ordering::SeqCst);
    say(stream, &reply)?;
    Ok(Served::Done("capture"))
}
