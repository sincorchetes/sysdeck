//! One command at a time, as a process, and bounded: the program by its absolute path, the arguments
//! one by one, **no shell**, a clean environment (`LC_ALL=C` and a `PATH` that is the folder of the
//! tools and nothing else), no standard input, no standard error, a deadline, and a cap on what it may
//! print. It is what the real command layers of the backups (`sysdeck-backup-zfs-run`,
//! `sysdeck-backup-btrfs-run`) have in common; each of them chooses the program, the arguments and the
//! deadline of each call, and reads what comes back.
//!
//! **A command that is past its deadline is killed and not waited for**: a process in the
//! uninterruptible state of a stuck file system or pool does not die, and the class that asked must
//! not hang with it.

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

mod dirs;

pub use dirs::{MOST_FOLDERS, ToolDirs};

use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(10);
const BUSY_TRIES: u32 = 20;
const BUSY_WAIT: Duration = Duration::from_millis(25);

/// What a command ended with. `stdout` is at most as long as it was allowed to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub success: bool,
    pub stdout: Vec<u8>,
}

/// Why a command was not run to its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// It could not be started, or its end could not be read.
    Spawn,
    /// It did not end in time and was abandoned.
    TimedOut,
    /// It printed more than may be read.
    TooMuch,
}

/// Runs `program` with `args`. `path` is the only thing in its `PATH`. A command that prints more than
/// `most_output` bytes is `TooMuch` (exactly that many are fine).
pub fn run(
    program: &Path,
    args: &[String],
    path: &Path,
    deadline: Duration,
    most_output: usize,
) -> Result<Output, Error> {
    let mut command = Command::new(program);
    command
        .args(args)
        .env_clear()
        .env("LC_ALL", "C")
        .env("PATH", path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = spawn(&mut command)?;
    let mut pipe = child.stdout.take().ok_or(Error::Spawn)?;
    let reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = (&mut pipe)
            .take(most_output as u64 + 1)
            .read_to_end(&mut bytes);
        bytes
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < deadline => thread::sleep(POLL),
            Ok(None) => {
                let _ = child.kill();
                return Err(Error::TimedOut);
            }
            Err(_) => return Err(Error::Spawn),
        }
    };
    let stdout = reader.join().map_err(|_| Error::Spawn)?;
    if stdout.len() > most_output {
        return Err(Error::TooMuch);
    }
    Ok(Output {
        success: status.success(),
        stdout,
    })
}

/// A program that is being replaced is briefly busy to `exec`: that, and only that, is tried again.
fn spawn(command: &mut Command) -> Result<Child, Error> {
    for _ in 0..BUSY_TRIES {
        match command.spawn() {
            Ok(child) => return Ok(child),
            Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                thread::sleep(BUSY_WAIT);
            }
            Err(_) => return Err(Error::Spawn),
        }
    }
    Err(Error::Spawn)
}
