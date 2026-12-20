//! The class's side of the restore socket: read the one request, restore, say how it went. While it
//! restores, a second thread watches the connection, as the one of the capture does: the other end
//! never sends anything after its request, so anything that arrives, or the end of the connection,
//! is it giving up, and `on_hangup` runs (the program ends, which is the only way to stop the writer
//! in the middle; what a killed restore leaves is taken by the next one).

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread;

use crate::{
    cycle::read_line,
    restore::{RestoreCounts, RestoreFailure, RestoreRequest, encode_reply},
    server::Served,
};

/// What the class does with a request that passed the wire.
pub trait Restorer {
    fn restore(&mut self, request: &RestoreRequest) -> Result<RestoreCounts, RestoreFailure>;
}

fn say(mut stream: &UnixStream, reply: &Result<RestoreCounts, RestoreFailure>) -> io::Result<()> {
    stream.write_all(encode_reply(reply).as_bytes())
}

/// One connection. The caller has set the time that the request has to arrive in; it is cleared here,
/// because a restore is long and the other end says nothing while it waits.
pub fn serve_restore(
    stream: &UnixStream,
    restorer: &mut impl Restorer,
    on_hangup: impl FnOnce() + Send + 'static,
) -> io::Result<Served> {
    let request = match read_line(stream).and_then(|line| RestoreRequest::decode(&line)) {
        Ok(request) => request,
        Err(why) => {
            say(stream, &Err(RestoreFailure::Refused))?;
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
    let reply = restorer.restore(&request);
    finished.store(true, Ordering::SeqCst);
    say(stream, &reply)?;
    Ok(Served::Done("restore"))
}
