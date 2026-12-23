//! The client of the socket of the unit: one connection for one volume, one line out and one line
//! back for each of the two things, with a total time for each wait and a bound on every line.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use sysdeck_backup_guest::{MAX_REPLY, Reply};
use sysdeck_backup_snap::{RunId, Source};

use super::{Freezer, Froze, Hold, Stop, Thawed};

/// The answer to `freeze`: the window of 15 s, a call of 10 s, and the thaw of a machine that failed
/// (3 tries of about 11 s) are the most that the unit spends before it answers.
pub const FREEZE_REPLY_WAIT: Duration = Duration::from_secs(60);
/// The answer to `thaw`: the same bound for the thaw of every machine.
pub const THAW_REPLY_WAIT: Duration = Duration::from_secs(60);
/// A line of ours is a few dozen bytes.
pub const WRITE_WAIT: Duration = Duration::from_secs(2);

pub struct SocketFreezer {
    path: PathBuf,
    freeze_wait: Duration,
    thaw_wait: Duration,
}

impl SocketFreezer {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            freeze_wait: FREEZE_REPLY_WAIT,
            thaw_wait: THAW_REPLY_WAIT,
        }
    }

    /// Other waits, for a test.
    #[must_use]
    pub fn waits(mut self, freeze: Duration, thaw: Duration) -> Self {
        self.freeze_wait = freeze;
        self.thaw_wait = thaw;
        self
    }
}

/// Why a line was not read.
enum Fault {
    /// No line came: the time ran out, the unit closed, or the read failed (**a read that a signal
    /// interrupted is this too**: the answer that was waited for did not come, and the safe thing is
    /// the same as for any other failure; the cycle installs no handler, so it does not happen).
    Gone,
    /// Too long, not text, or not a line of the unit.
    Bad,
}

/// One line of the unit, whole, in `wait` at the most: a unit that sends a byte at a time does not
/// get more time with each byte, and one that never ends a line is cut at the bound.
fn read_reply(stream: &mut UnixStream, wait: Duration) -> Result<Reply, Fault> {
    let until = Instant::now() + wait;
    let mut line = Vec::new();
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Fault::Gone);
        }
        stream
            .set_read_timeout(Some(left))
            .map_err(|_| Fault::Gone)?;
        let mut one = [0u8; 1];
        if !matches!(stream.read(&mut one), Ok(1)) {
            return Err(Fault::Gone);
        }
        let [byte] = one;
        if byte == b'\n' {
            break;
        }
        if line.len() == MAX_REPLY {
            return Err(Fault::Bad);
        }
        line.push(byte);
    }
    let text = String::from_utf8(line).map_err(|_| Fault::Bad)?;
    Reply::parse(&text).map_err(|_| Fault::Bad)
}

impl Freezer for SocketFreezer {
    fn freeze(&mut self, run: RunId, source: &Source) -> Result<Froze, Stop> {
        let mut stream = UnixStream::connect(&self.path).map_err(|_| Stop::Unreachable)?;
        stream
            .set_write_timeout(Some(WRITE_WAIT))
            .map_err(|_| Stop::Unreachable)?;
        stream
            .write_all(format!("freeze {run} {source}\n").as_bytes())
            .map_err(|_| Stop::Unreachable)?;
        match read_reply(&mut stream, self.freeze_wait) {
            Ok(Reply::Ready(frozen)) if frozen > 0 => Ok(Froze::Ready {
                frozen,
                hold: Box::new(SocketHold {
                    stream,
                    wait: self.thaw_wait,
                }),
            }),
            Ok(Reply::Nothing) => Ok(Froze::Nothing),
            Ok(Reply::Abort(machines)) => Err(Stop::Abort(machines)),
            Ok(Reply::Busy) => Err(Stop::Busy),
            Ok(Reply::Unavailable) => Err(Stop::Unavailable),
            Ok(Reply::Refused(code)) => Err(Stop::Refused(code)),
            Ok(_) | Err(Fault::Bad) => Err(Stop::Garbled),
            Err(Fault::Gone) => Err(Stop::Unreachable),
        }
    }
}

/// The connection, open, with the machines frozen behind it. Dropping it closes it.
#[derive(Debug)]
pub struct SocketHold {
    stream: UnixStream,
    wait: Duration,
}

impl Hold for SocketHold {
    fn thaw(self: Box<Self>) -> Thawed {
        let Self { mut stream, wait } = *self;
        // A failure to write is not a failure to thaw: the unit may have thawed by itself (the watchdog)
        // and closed, and what it said then is waiting to be read.
        let _ = stream.write_all(b"thaw\n");
        match read_reply(&mut stream, wait) {
            Ok(Reply::Thawed) => Thawed::Thawed,
            Ok(Reply::ThawFailed(count)) => Thawed::ThawFailed(count),
            Ok(Reply::Deadline) => Thawed::Deadline,
            _ => Thawed::Lost,
        }
    }
}
