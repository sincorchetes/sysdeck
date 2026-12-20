//! The command layer: **one** place where a call becomes a process, and the two things of the machine
//! that are not a command (the table of mounts and the folder of our snapshots). Here they are traits,
//! so that everything above is tested with fakes; the real ones (bounded in time and in output, with
//! the path of each tool of its own, and the checks of the folder) are a later step and live in the
//! unit that has the capability.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use crate::argv::Call;

/// What a command ended with. `stdout` is already bounded by whoever ran it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub success: bool,
    pub stdout: String,
}

impl Output {
    pub fn ok(stdout: &str) -> Self {
        Self {
            success: true,
            stdout: stdout.to_owned(),
        }
    }

    pub fn failed() -> Self {
        Self {
            success: false,
            stdout: String::new(),
        }
    }
}

/// Why a command was not run to its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecError {
    Spawn,
    TimedOut,
    TooMuch,
}

pub trait Exec {
    fn run(&mut self, call: &Call) -> Result<Output, ExecError>;
}

/// The table of mounts could not be read, or the folder could not be made as it has to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostError;

pub trait Host {
    /// `/proc/self/mountinfo`, bounded.
    fn mountinfo(&mut self) -> Result<String, HostError>;
    /// Our folder at the top level of a file system, `0700` and root's. It is made if it is not there;
    /// **one that is there and is not a plain folder of root's with that mode is an error**, never
    /// adopted.
    fn private_folder(&mut self, path: &Path) -> Result<(), HostError>;
}

/// A command layer that answers what it was told to, in order, and says what it was asked that it
/// was not told about.
#[derive(Debug, Default)]
pub struct FakeExec {
    script: VecDeque<(Call, Result<Output, ExecError>)>,
    pub seen: Vec<Call>,
    pub unexpected: Vec<Call>,
}

impl FakeExec {
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn expect(mut self, call: Call, answer: Result<Output, ExecError>) -> Self {
        self.script.push_back((call, answer));
        self
    }

    pub fn left(&self) -> usize {
        self.script.len()
    }
}

impl Exec for FakeExec {
    fn run(&mut self, call: &Call) -> Result<Output, ExecError> {
        self.seen.push(call.clone());
        match self.script.front() {
            Some((expected, _)) if expected == call => self
                .script
                .pop_front()
                .map_or(Err(ExecError::Spawn), |(_, answer)| answer),
            _ => {
                self.unexpected.push(call.clone());
                Err(ExecError::Spawn)
            }
        }
    }
}

/// The table and the folders, as the test says them.
#[derive(Debug, Default)]
pub struct FakeHost {
    pub table: String,
    pub unreadable: bool,
    pub refuses_folder: bool,
    pub folders: Vec<PathBuf>,
    /// The tables that the next readings give, one for each reading, after the first one.
    pub after: std::collections::VecDeque<String>,
}

impl Host for FakeHost {
    fn mountinfo(&mut self) -> Result<String, HostError> {
        if self.unreadable {
            Err(HostError)
        } else {
            let now = self.table.clone();
            if let Some(next) = self.after.pop_front() {
                self.table = next;
            }
            Ok(now)
        }
    }

    fn private_folder(&mut self, path: &Path) -> Result<(), HostError> {
        if self.refuses_folder {
            return Err(HostError);
        }
        self.folders.push(path.to_owned());
        Ok(())
    }
}
