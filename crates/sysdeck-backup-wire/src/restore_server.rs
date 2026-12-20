//! The class's side of the restore socket: read the one request, do it, say how it went. A restore is
//! long, and while it goes a second thread watches the connection, as the one of the capture does: the
//! other end never sends anything after its request, so anything that arrives, or the end of the
//! connection, is it giving up, and `on_hangup` runs (the program ends, which is the only way to stop
//! the writer in the middle; what a killed restore leaves is taken by the next one). A list is short,
//! is answered at once and has nobody to give up.

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread;
use std::time::{Duration, Instant};

use crate::{
    cycle::read_line,
    listing::{Snapshots, Tree, encode_snapshots, encode_tree},
    progress::{Progress, encode_progress},
    restore::{
        Asked, RestoreCounts, RestoreFailure, RestoreRequest, TreeRequest, encode_failure,
        encode_reply,
    },
    server::Served,
};

/// What the class does with a request that passed the wire. A class that does not list refuses.
pub trait Restorer {
    /// `progress` is told what is whole as the restore goes; the server decides how often that is said.
    fn restore(
        &mut self,
        request: &RestoreRequest,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<RestoreCounts, RestoreFailure>;

    fn snapshots(&mut self) -> Result<Snapshots, RestoreFailure> {
        Err(RestoreFailure::Refused)
    }

    fn tree(&mut self, _request: &TreeRequest) -> Result<Tree, RestoreFailure> {
        Err(RestoreFailure::Refused)
    }
}

fn say(mut stream: &UnixStream, text: &str) -> io::Result<()> {
    stream.write_all(text.as_bytes())
}

/// How often what is whole is told to the other end while a restore goes.
pub const PROGRESS_EVERY: Duration = Duration::from_secs(1);

/// One connection. The caller has set the time that the request has to arrive in; it is cleared when
/// a restore begins, because it is long and the other end says nothing while it waits.
pub fn serve_restore(
    stream: &UnixStream,
    restorer: &mut impl Restorer,
    on_hangup: impl FnOnce() + Send + 'static,
) -> io::Result<Served> {
    serve_restore_telling(stream, restorer, PROGRESS_EVERY, on_hangup)
}

/// The same, telling the progress at most once in `every` (the tests do not wait for a second).
pub fn serve_restore_telling(
    stream: &UnixStream,
    restorer: &mut impl Restorer,
    every: Duration,
    on_hangup: impl FnOnce() + Send + 'static,
) -> io::Result<Served> {
    let asked = match read_line(stream).and_then(|line| Asked::decode(&line)) {
        Ok(asked) => asked,
        Err(why) => {
            say(stream, &encode_failure(RestoreFailure::Refused))?;
            return Ok(Served::Refused(why));
        }
    };
    match asked {
        Asked::Snapshots => {
            say(stream, &encode_snapshots(&restorer.snapshots()))?;
            Ok(Served::Done("snapshots"))
        }
        Asked::Tree(request) => {
            say(stream, &encode_tree(&restorer.tree(&request)))?;
            Ok(Served::Done("tree"))
        }
        Asked::Restore(request) => {
            stream.set_read_timeout(None)?;
            let finished = Arc::new(AtomicBool::new(false));
            let (mut watched, seen) = (stream.try_clone()?, Arc::clone(&finished));
            thread::spawn(move || {
                let _ = watched.read(&mut [0u8; 1]);
                if !seen.load(Ordering::SeqCst) {
                    on_hangup();
                }
            });
            let mut last = Instant::now();
            let mut tell = |so_far: Progress| {
                if last.elapsed() >= every {
                    last = Instant::now();
                    let _ = say(stream, &encode_progress(&so_far));
                }
            };
            let reply = restorer.restore(&request, &mut tell);
            finished.store(true, Ordering::SeqCst);
            say(stream, &encode_reply(&reply))?;
            Ok(Served::Done("restore"))
        }
    }
}
