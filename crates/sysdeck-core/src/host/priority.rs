//! Changing the niceness of one process.
//!
//! Like signalling, it has no D-Bus API: systemd sets `Nice=` on a *unit*, never on a
//! single process. It is the documented exception in `AGENTS.md`: the kernel's
//! `setpriority`, through `rustix`, with no spawned `renice`. The caller names the
//! process by pid *and* start time, and the change is made only if they still match.
//! `setpriority` takes a pid and there is no descriptor form of it, so a pid reused
//! between the check and the call could still be hit; the harm is a changed niceness,
//! which the user sees and can change back.

use rustix::{
    io::Errno,
    process::{Pid, setpriority_process},
};

use super::signal::started_at;

const HIGHEST: i32 = -20;
const LOWEST: i32 = 19;

/// A niceness the menu offers: from -20 (takes the CPU first) to 19 (yields it first).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Nice(i32);

impl Nice {
    /// The values the menu shows, from the most to the least greedy.
    pub const ALL: [Nice; 9] = [
        Nice(HIGHEST),
        Nice(-15),
        Nice(-10),
        Nice(-5),
        Nice(0),
        Nice(5),
        Nice(10),
        Nice(15),
        Nice(LOWEST),
    ];

    pub fn value(self) -> i32 {
        self.0
    }

    /// The menu's niceness with this value, if there is one: what travels over D-Bus is
    /// the number, and anything off the list is refused.
    pub fn from_value(value: i32) -> Option<Nice> {
        Nice::ALL.into_iter().find(|nice| nice.value() == value)
    }

    /// Asking for more than the default share of the CPU is what needs privileges, so
    /// it is what asks "are you sure" first.
    pub fn needs_confirmation(self) -> bool {
        self.0 < 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PriorityError {
    /// The process has ended, or its pid now belongs to another process.
    Gone,
    /// The kernel does not let this user give that process that niceness.
    NotPermitted,
    /// The priority service refused: the user cancelled the password or polkit said no.
    Denied,
    Failed(String),
}

impl std::fmt::Display for PriorityError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Gone => f.write_str("the process is gone"),
            Self::NotPermitted => f.write_str("not permitted to change the process"),
            Self::Denied => f.write_str("the authorization was refused"),
            Self::Failed(reason) => write!(f, "could not change the process: {reason}"),
        }
    }
}

impl std::error::Error for PriorityError {}

/// Gives the process `pid` that started at `start_ticks` (as `/proc` counts it) the
/// niceness `nice`, if it is still that process.
pub fn set_nice(pid: u32, start_ticks: u64, nice: Nice) -> Result<(), PriorityError> {
    // Pid 0 would mean "this very process" to the kernel, so it is refused here.
    let target = i32::try_from(pid)
        .ok()
        .and_then(Pid::from_raw)
        .ok_or(PriorityError::Gone)?;
    if started_at(pid) != Some(start_ticks) {
        return Err(PriorityError::Gone);
    }
    setpriority_process(Some(target), nice.value()).map_err(error_of)
}

fn error_of(errno: Errno) -> PriorityError {
    match errno {
        Errno::SRCH => PriorityError::Gone,
        // `EPERM` when the process is another user's, `EACCES` when it is one's own but
        // the niceness asked for is below what the user may set.
        Errno::PERM | Errno::ACCESS => PriorityError::NotPermitted,
        other => PriorityError::Failed(other.to_string()),
    }
}

#[cfg(test)]
mod tests;
