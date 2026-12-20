//! The two sockets the calendar talks to: the class that copies (the question) and the driver of
//! the runs (the request, and the wait for its end).

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use sysdeck_backup_snap::{CopyFailure, LvmName};
use sysdeck_backup_wire::{Beginning, CycleRequest, Reach, UnixDial, probe, read_line};

use crate::world::{Cycles, Destination, Ran};

/// The class opens the repository to answer, which takes seconds on a big one.
const PROBE_WAIT: Duration = Duration::from_secs(120);
/// A run that waits for a place says nothing until it has one.
const BEGIN_WAIT: Duration = Duration::from_secs(120);

pub struct CaptureSocket(UnixDial);

impl CaptureSocket {
    pub fn new(socket: impl Into<PathBuf>) -> Self {
        Self(UnixDial::new(socket))
    }
}

impl Destination for CaptureSocket {
    fn reach(&mut self) -> Result<Reach, CopyFailure> {
        probe(&mut self.0, PROBE_WAIT)
    }
}

pub struct CycleSocket(PathBuf);

impl CycleSocket {
    pub fn new(socket: impl Into<PathBuf>) -> Self {
        Self(socket.into())
    }
}

/// How the last line of a run says it ended: `Done` for `END state=done ...`, `Failed` for
/// `aborted` and `dirty`, and `None` for anything else, which is not a line of a run.
pub fn end_of_run(line: &str) -> Option<Ran> {
    let mut words = line.split(' ');
    if words.next()? != "END" {
        return None;
    }
    match words.next()? {
        "state=done" => Some(Ran::Done),
        "state=aborted" | "state=dirty" => Some(Ran::Failed),
        _ => None,
    }
}

impl Cycles for CycleSocket {
    fn run(&mut self, vg: &LvmName, lv: &LvmName) -> Ran {
        let Ok(mut stream) = UnixStream::connect(&self.0) else {
            return Ran::NotBegun;
        };
        let request = CycleRequest {
            vg: vg.clone(),
            lv: lv.clone(),
        };
        if stream.set_read_timeout(Some(BEGIN_WAIT)).is_err() {
            return Ran::NotBegun;
        }
        if stream.write_all(request.encode().as_bytes()).is_err() {
            return Ran::NotBegun;
        }
        match read_line(&stream).and_then(|line| Beginning::decode(&line)) {
            Ok(Beginning::Began(_)) => {}
            Ok(Beginning::Not(sysdeck_backup_wire::Refusal::Busy)) => return Ran::Busy,
            _ => return Ran::NotBegun,
        }
        // The run is long, and it is the run that ends it (`RuntimeMaxSec=` of its unit).
        if stream.set_read_timeout(None).is_err() {
            return Ran::Lost;
        }
        read_line(&stream)
            .ok()
            .and_then(|line| end_of_run(&line))
            .unwrap_or(Ran::Lost)
    }
}
