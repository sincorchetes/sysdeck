//! One command at a time, as a process, and bounded: the program by its absolute path, the arguments
//! one by one, **no shell**, a clean environment (`LC_ALL=C` and a `PATH` that is the folder of the
//! tools and nothing else), no standard input, no standard error, a deadline, and a cap on what it may
//! print. It is what the real command layers of the backups (`sysdeck-backup-zfs-run`,
//! `sysdeck-backup-btrfs-run`) have in common; each of them chooses the program, the arguments and the
//! deadline of each call, and reads what comes back.
//!
//! `run_said` is the same bound for a command whose caller made it (its program, arguments and
//! environment), needs what it said on its standard error, or gives it one short line to read: the
//! runners of ZFS and of ufw, which answer a person with the words of the tool.
//!
//! **A command that is past its deadline is not waited for**: a process in the uninterruptible
//! state of a stuck file system or pool does not die, and the class that asked must not hang with
//! it. It is told to die here, and that is not what ends it everywhere: the units of the classes
//! that run as root filter `kill` out (`SystemCallFilter=~kill`), so there the call is refused and
//! the command goes on until the class, which answers `TimedOut` and ends, is gone. Then systemd
//! signals what is left in the group of the unit and kills it after `TimeoutStopSec`. Those units
//! say so (`KillMode=control-group`), and `tests/units.rs` holds them to it.

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )
)]

mod dirs;

pub use dirs::{MOST_FOLDERS, ToolDirs};

use std::io::{Read, Write};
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

/// What has `mount` of util-linux ask with mount(2) and not with the newer calls. With those, a
/// profile of AppArmor sees a move and no option, and cannot tell a mount that is read only from one
/// that is not (L1 of `docs/design/security-audit.md`). It means nothing to the other commands.
pub const MOUNT_CALL: (&str, &str) = ("LIBMOUNT_FORCE_MOUNT2", "always");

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
        .env(MOUNT_CALL.0, MOUNT_CALL.1);
    let said = bounded(&mut command, None, deadline, most_output, false)?;
    Ok(Output {
        success: said.success,
        stdout: said.stdout,
    })
}

/// What a command ended with, and what it said on both of its outputs. Each is at most as long as
/// it was allowed to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub success: bool,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// The most that a command is given to read: it is written before the command is waited for, so
/// it has to fit in a pipe whatever the command does with it.
pub const MOST_INPUT: usize = 4096;

/// Runs `command`, which the caller made with its program, arguments and environment, under the same
/// deadline, and reads up to `most_output` bytes of each of its outputs (more, on either, is
/// `TooMuch`). `input`, of at most `MOST_INPUT` bytes, is what it finds on its standard input, which
/// is then closed; with none it has no standard input.
pub fn run_said(
    command: &mut Command,
    input: Option<&[u8]>,
    deadline: Duration,
    most_output: usize,
) -> Result<Said, Error> {
    bounded(command, input, deadline, most_output, true)
}

/// A thread that reads up to one byte more than `most` from a pipe and lets go of it.
fn reader(mut pipe: impl Read + Send + 'static, most: usize) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = (&mut pipe)
            .take((most as u64).saturating_add(1))
            .read_to_end(&mut bytes);
        bytes
    })
}

fn bounded(
    command: &mut Command,
    input: Option<&[u8]>,
    deadline: Duration,
    most_output: usize,
    with_stderr: bool,
) -> Result<Said, Error> {
    if input.is_some_and(|bytes| bytes.len() > MOST_INPUT) {
        return Err(Error::Spawn);
    }
    let pipe_if = |wanted: bool| {
        if wanted {
            Stdio::piped()
        } else {
            Stdio::null()
        }
    };
    command
        .stdin(pipe_if(input.is_some()))
        .stdout(Stdio::piped())
        .stderr(pipe_if(with_stderr));
    let mut child = spawn(command)?;
    if let (Some(bytes), Some(mut stdin)) = (input, child.stdin.take()) {
        // It fits in the pipe, so this does not wait; a command that ended already is told below.
        let _ = stdin.write_all(bytes);
    }
    let stdout = reader(child.stdout.take().ok_or(Error::Spawn)?, most_output);
    let stderr = child.stderr.take().map(|pipe| reader(pipe, most_output));
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < deadline => thread::sleep(POLL),
            Ok(None) => {
                // Refused where the unit filters `kill`: systemd ends the command then, once
                // this process is gone. Nothing here depends on which of the two it is.
                let _ = child.kill();
                return Err(Error::TimedOut);
            }
            Err(_) => return Err(Error::Spawn),
        }
    };
    let stdout = stdout.join().map_err(|_| Error::Spawn)?;
    let stderr = match stderr {
        Some(stderr) => stderr.join().map_err(|_| Error::Spawn)?,
        None => Vec::new(),
    };
    if stdout.len() > most_output || stderr.len() > most_output {
        return Err(Error::TooMuch);
    }
    Ok(Said {
        success: status.success(),
        stdout,
        stderr,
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
