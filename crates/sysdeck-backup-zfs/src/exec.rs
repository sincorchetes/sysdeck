//! The command layer: **one** place where a call becomes a process. Here it is a trait, so that
//! everything above it is tested with a fake; the real one (bounded in time and in output, with the
//! path of each tool of its own) is a later step and lives in the unit that has the capability.

use std::collections::VecDeque;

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
    /// It could not be started.
    Spawn,
    /// It did not end in time and was abandoned.
    TimedOut,
    /// It printed more than may be read.
    TooMuch,
}

pub trait Exec {
    fn run(&mut self, call: &Call) -> Result<Output, ExecError>;
}

/// A command layer that answers what it was told to, in order, and says what it was asked that it
/// was not told about.
#[derive(Debug, Default)]
pub struct FakeExec {
    script: VecDeque<(Call, Result<Output, ExecError>)>,
    /// Every call that was made, in order.
    pub seen: Vec<Call>,
    /// The calls that were not the next one in the script.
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

    /// How many answers were not used.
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
