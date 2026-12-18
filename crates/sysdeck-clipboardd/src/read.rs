//! Reading what a program offers through a pipe, bounded: by how much, and by how long. A program
//! that does not answer, or that never stops, must not stop the service or fill its memory.

use std::{
    os::fd::OwnedFd,
    time::{Duration, Instant},
};

use rustix::event::{PollFd, PollFlags, poll};

/// Most reads going on at once; a copy that comes while all are busy is not kept.
pub const MOST_READING: usize = 4;

/// Whether another read may start while `going` are going on.
pub fn may_start(going: usize) -> bool {
    going < MOST_READING
}

/// How long a program has to give all of what it copied.
pub const WAIT: Duration = Duration::from_secs(5);

/// Why nothing was read.
#[derive(Debug, PartialEq, Eq)]
pub enum Fail {
    /// There was more than the limit.
    TooLong,
    /// It did not finish in time.
    Slow,
    /// The pipe failed.
    Broken,
}

/// All of what comes through `pipe` until it is closed, if it is no more than `limit` bytes and
/// comes within `wait`.
pub fn up_to(pipe: &OwnedFd, limit: usize, wait: Duration) -> Result<Vec<u8>, Fail> {
    let deadline = Instant::now() + wait;
    let mut content = Vec::new();
    let mut chunk = vec![0_u8; 64 * 1024];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Fail::Slow);
        }
        let mut waiting = [PollFd::new(pipe, PollFlags::IN)];
        let timeout = rustix::event::Timespec {
            tv_sec: left.as_secs() as i64,
            tv_nsec: i64::from(left.subsec_nanos()),
        };
        match poll(&mut waiting, Some(&timeout)) {
            Ok(0) => return Err(Fail::Slow),
            Ok(_) => {}
            Err(rustix::io::Errno::INTR) => continue,
            Err(_) => return Err(Fail::Broken),
        }
        match rustix::io::read(pipe, &mut chunk) {
            Ok(0) => return Ok(content),
            Ok(count) => {
                if content.len() + count > limit {
                    return Err(Fail::TooLong);
                }
                content.extend_from_slice(&chunk[..count]);
            }
            Err(rustix::io::Errno::INTR | rustix::io::Errno::AGAIN) => {}
            Err(_) => return Err(Fail::Broken),
        }
    }
}

#[cfg(test)]
mod tests;
