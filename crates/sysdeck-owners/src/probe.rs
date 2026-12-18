//! The service's side of the channel: the probe that reads `/proc` for it, started before the
//! service confines itself, and what the service does when it is not there.
//!
//! A probe that cannot be started, that dies, that is slow or that says what it should not is
//! gone for good: every program is then "not told", so every owner-only call is refused. The
//! service is not left to guess, and nothing restarts the probe behind its back.

use std::{
    io,
    os::fd::{BorrowedFd, OwnedFd},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{Mutex, PoisonError},
    time::Duration,
};

use crate::{
    Denied, ROOT, channel,
    channel::Received,
    program_wire,
    programs::{Program, Unidentified},
    wire,
};

/// What the probe is given to answer in: it is quick (a link, a file and a folder), so a longer
/// wait than this is a probe that is stuck.
const WAIT: Duration = Duration::from_secs(2);
/// What the probe that reads and hashes a whole file is given: the time it gives itself for a file
/// (`programs::BUDGET`) and a margin. A longer wait than this is a probe that is stuck.
const PROGRAM_WAIT: Duration = Duration::from_secs(12);

/// The file name of the probe, which is next to the service's own.
pub const PROGRAM: &str = "sysdeck-owners-probe";

pub struct Probe {
    // The channel and the process behind it; nothing once the probe is given up.
    live: Mutex<Option<(OwnedFd, Option<Child>)>>,
}

impl Probe {
    /// A probe that is not there: nobody is told.
    pub fn gone() -> Self {
        Self {
            live: Mutex::new(None),
        }
    }

    /// The probe that runs next to the program that asks, for the owners that `trusted` makes
    /// and the executables that are called `names`. If it cannot be started, that is said and
    /// the probe is gone.
    pub fn start(trusted: u32, names: &[&str]) -> Self {
        Self::start_waiting(trusted, names, WAIT)
    }

    /// The probe that says which program a process runs, whoever it is (for the Secret Service),
    /// and not whether it is an owner. It is a probe of its own, apart from the one of the owners,
    /// because it reads and hashes whole files and may take a while: a slow one must not hold the
    /// answers that the owners are waiting for.
    pub fn start_for_programs() -> Self {
        Self::start_waiting(ROOT, &[], PROGRAM_WAIT)
    }

    fn start_waiting(trusted: u32, names: &[&str], wait: Duration) -> Self {
        let started = std::env::current_exe()
            .map(|exe| exe.with_file_name(PROGRAM))
            .and_then(|program| Self::spawn_waiting(&program, trusted, names, wait));
        started.unwrap_or_else(|error| {
            eprintln!("sysdeck-owners: the probe did not start ({error}): no program will be told");
            Self::gone()
        })
    }

    pub fn spawn(program: &Path, trusted: u32, names: &[&str]) -> io::Result<Self> {
        Self::spawn_waiting(program, trusted, names, WAIT)
    }

    fn spawn_waiting(
        program: &Path,
        trusted: u32,
        names: &[&str],
        wait: Duration,
    ) -> io::Result<Self> {
        let (ours, theirs) = channel::pair()?;
        channel::bound_the_wait(&ours, wait)?;
        let child = Command::new(program)
            .arg(trusted.to_string())
            .args(names)
            .stdin(Stdio::from(theirs))
            .stdout(Stdio::null())
            .spawn()?;
        Ok(Self::over(ours, Some(child)))
    }

    /// A probe at the other end of `channel`. The tests serve the other end themselves.
    pub fn over(channel: OwnedFd, child: Option<Child>) -> Self {
        Self {
            live: Mutex::new(Some((channel, child))),
        }
    }

    /// Whether the probe is given up (or never was): nobody can be told.
    pub fn is_gone(&self) -> bool {
        self.live
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_none()
    }

    /// Whether the process that `pidfd` holds, which is `pid`, runs one of the owners.
    pub fn identify(&self, pid: u32, pidfd: BorrowedFd<'_>) -> Result<(), Denied> {
        let mut live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        let Some((channel, _)) = live.as_ref() else {
            return Err(Denied::Unknown);
        };
        match ask(channel, pid, pidfd) {
            Ok(verdict) => verdict,
            Err(why) => {
                eprintln!("sysdeck-owners: the probe is gone ({why}): no program will be told");
                give_up(&mut live);
                Err(Denied::Unknown)
            }
        }
    }
}

impl Probe {
    /// Which program the process that `pidfd` holds, which is `pid`, runs. A probe that is gone
    /// or that fails tells nothing: the process is "gone", which is a no.
    pub fn program(&self, pid: u32, pidfd: BorrowedFd<'_>) -> Result<Program, Unidentified> {
        let mut live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        let Some((channel, _)) = live.as_ref() else {
            return Err(Unidentified::Gone);
        };
        match ask_program(channel, pid, pidfd) {
            Ok(answer) => answer,
            Err(why) => {
                eprintln!("sysdeck-owners: the probe is gone ({why}): no program will be told");
                give_up(&mut live);
                Err(Unidentified::Gone)
            }
        }
    }
}

fn ask_program(
    channel: &OwnedFd,
    pid: u32,
    pidfd: BorrowedFd<'_>,
) -> Result<Result<Program, Unidentified>, &'static str> {
    channel::send(channel, &program_wire::request(pid), Some(pidfd))
        .map_err(|_| "it cannot be written to")?;
    // One byte more than the longest reply, so that a longer one is seen as one.
    let mut buffer = [0u8; program_wire::REPLY_MOST + 1];
    match channel::receive(channel, &mut buffer) {
        Ok(Received::Message { len, fd: None }) => {
            program_wire::answer_of(&buffer[..len]).ok_or("it said what it should not")
        }
        Ok(Received::Message { .. } | Received::Refused) => Err("it said what it should not"),
        Ok(Received::Closed) => Err("it closed the channel"),
        Err(_) => Err("it did not answer in time"),
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        let mut live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        give_up(&mut live);
    }
}

/// The channel is closed, which ends a probe that is well, and one that is not is killed.
fn give_up(live: &mut Option<(OwnedFd, Option<Child>)>) {
    if let Some((channel, child)) = live.take() {
        drop(channel);
        if let Some(mut child) = child {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn ask(
    channel: &OwnedFd,
    pid: u32,
    pidfd: BorrowedFd<'_>,
) -> Result<Result<(), Denied>, &'static str> {
    channel::send(channel, &wire::request(pid), Some(pidfd))
        .map_err(|_| "it cannot be written to")?;
    // One byte more than the longest reply, so that a longer one is seen as one.
    let mut buffer = [0u8; wire::REPLY_MOST + 1];
    match channel::receive(channel, &mut buffer) {
        Ok(Received::Message { len, fd: None }) => {
            wire::verdict_of(&buffer[..len]).ok_or("it said what it should not")
        }
        Ok(Received::Message { .. } | Received::Refused) => Err("it said what it should not"),
        Ok(Received::Closed) => Err("it closed the channel"),
        Err(_) => Err("it did not answer in time"),
    }
}
