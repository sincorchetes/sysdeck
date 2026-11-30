//! Sending a signal to one process.
//!
//! systemd has no call for this: `KillUnit` signals the processes of a *unit*, and a
//! single process has no D-Bus API. It is the documented exception in `AGENTS.md`: the
//! kernel's `pidfd_open` and `pidfd_send_signal`, through `rustix`, with no spawned
//! `kill`. The caller names the process by pid *and* start time and the signal goes
//! only if they still match, so a pid the kernel has handed to another process in the
//! meantime is never signalled.

use std::fs;

use rustix::{
    io::Errno,
    process::{Pid, PidfdFlags, Signal as Raw, pidfd_open, pidfd_send_signal},
};

use super::process::parse;

/// The signals the menu offers: a fixed list, in the order it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Signal {
    Term,
    Kill,
    Hup,
    Int,
    Quit,
    Stop,
    Cont,
    Usr1,
    Usr2,
}

impl Signal {
    pub const ALL: [Signal; 9] = [
        Signal::Term,
        Signal::Kill,
        Signal::Hup,
        Signal::Int,
        Signal::Quit,
        Signal::Stop,
        Signal::Cont,
        Signal::Usr1,
        Signal::Usr2,
    ];

    /// `SIGTERM`: the name that is shown and that travels over D-Bus, never a number,
    /// which differs between architectures.
    pub fn name(self) -> &'static str {
        match self {
            Signal::Term => "SIGTERM",
            Signal::Kill => "SIGKILL",
            Signal::Hup => "SIGHUP",
            Signal::Int => "SIGINT",
            Signal::Quit => "SIGQUIT",
            Signal::Stop => "SIGSTOP",
            Signal::Cont => "SIGCONT",
            Signal::Usr1 => "SIGUSR1",
            Signal::Usr2 => "SIGUSR2",
        }
    }

    pub fn from_name(name: &str) -> Option<Signal> {
        Signal::ALL.into_iter().find(|signal| signal.name() == name)
    }

    /// Whether to ask "are you sure" first: everything but `SIGCONT`, which only
    /// resumes a process.
    pub fn needs_confirmation(self) -> bool {
        self != Signal::Cont
    }

    fn raw(self) -> Raw {
        match self {
            Signal::Term => Raw::TERM,
            Signal::Kill => Raw::KILL,
            Signal::Hup => Raw::HUP,
            Signal::Int => Raw::INT,
            Signal::Quit => Raw::QUIT,
            Signal::Stop => Raw::STOP,
            Signal::Cont => Raw::CONT,
            Signal::Usr1 => Raw::USR1,
            Signal::Usr2 => Raw::USR2,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignalError {
    /// The process has ended, or its pid now belongs to another process.
    Gone,
    /// The kernel does not let this user signal that process.
    NotPermitted,
    /// Process 1 is never signalled: some signals reboot the machine.
    Protected,
    /// The signals service refused: the user cancelled the password or polkit said no.
    Denied,
    Failed(String),
}

impl std::fmt::Display for SignalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Gone => f.write_str("the process is gone"),
            Self::NotPermitted => f.write_str("not permitted to signal the process"),
            Self::Protected => f.write_str("process 1 is never signalled"),
            Self::Denied => f.write_str("the authorization was refused"),
            Self::Failed(reason) => write!(f, "could not signal the process: {reason}"),
        }
    }
}

impl std::error::Error for SignalError {}

/// Sends `signal` to the process `pid` that started at `start_ticks` (as `/proc` counts
/// it), if it is still that process.
pub fn send(pid: u32, start_ticks: u64, signal: Signal) -> Result<(), SignalError> {
    let target = i32::try_from(pid)
        .ok()
        .and_then(Pid::from_raw)
        .ok_or(SignalError::Gone)?;
    if target == Pid::INIT {
        return Err(SignalError::Protected);
    }
    // The descriptor stays bound to the process that had this pid when it was opened,
    // so the start time read next can only disagree if that process is gone.
    let handle = pidfd_open(target, PidfdFlags::empty()).map_err(error_of)?;
    if started_at(pid) != Some(start_ticks) {
        return Err(SignalError::Gone);
    }
    pidfd_send_signal(&handle, signal.raw()).map_err(error_of)
}

/// When the process `pid` started, in the ticks `/proc/<pid>/stat` gives.
pub(super) fn started_at(pid: u32) -> Option<u64> {
    let text = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    parse::stat(&text).ok().map(|stat| stat.start_ticks)
}

fn error_of(errno: Errno) -> SignalError {
    match errno {
        Errno::SRCH => SignalError::Gone,
        Errno::PERM => SignalError::NotPermitted,
        other => SignalError::Failed(other.to_string()),
    }
}

#[cfg(test)]
mod tests;
