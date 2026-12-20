//! A restore: asked for, pinned, confirmed, followed until it ends, and stopped.
//!
//! What is sent is what was pinned when `r` was pressed. The service answers with a job and the panel
//! asks about it every second; **nothing here waits for anything**, and each answer is taken only if
//! it is for the restore that goes.

use super::{Browser, Command, Hint, Outcome, join};
use crate::model::{Failure, JobState, Pin, Status};

/// How many answers in a row may fail before the panel stops asking and says so.
pub const MOST_MISSES: u8 = 5;

/// The restore that goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Running {
    pub pin: Pin,
    /// The service gives it when it begins; until then there is nothing to ask about or to stop.
    pub job: Option<String>,
    pub files: u64,
    pub bytes: u64,
    /// A stop was asked for.
    pub cancelling: bool,
    misses: u8,
}

impl Running {
    fn new(pin: Pin) -> Self {
        Self {
            pin,
            job: None,
            files: 0,
            bytes: 0,
            cancelling: false,
            misses: 0,
        }
    }
}

/// Nothing more will come of the job: it ended, or the service does not know it.
pub fn ends(read: &Result<Status, Failure>) -> bool {
    match read {
        Ok(status) => status.ended(),
        Err(failure) => *failure == Failure::Missing,
    }
}

impl Browser {
    /// `r`: pins the entry under the cursor and waits for the answer to the question.
    pub fn ask_restore(&mut self) {
        self.outcome = None;
        if self.running.is_some() {
            self.outcome = Some(Outcome::Hint(Hint::RestoreGoing));
            return;
        }
        let Some(place) = self.place.as_ref() else {
            self.outcome = Some(Outcome::Hint(Hint::OpenASnapshot));
            return;
        };
        let Some(entry) = self.entry().filter(|entry| entry.restorable()) else {
            self.outcome = Some(Outcome::Hint(Hint::NothingToRestore));
            return;
        };
        self.confirm = Some(Pin {
            snapshot: place.snapshot.id.clone(),
            path: join(&place.path, &entry.name),
            id: entry.id.clone(),
            name: entry.name.clone(),
        });
    }

    /// The answer to the question: `yes` sends what was pinned, anything else drops it.
    pub fn answer(&mut self, yes: bool) -> Option<Command> {
        let pin = self.confirm.take()?;
        if !yes {
            return None;
        }
        self.outcome = None;
        self.running = Some(Running::new(pin.clone()));
        Some(Command::Restore(pin))
    }

    /// `x`: tells the restore that goes to stop. There is one stop for each restore.
    pub fn ask_stop(&mut self) -> Option<Command> {
        let running = self.running.as_mut()?;
        let Some(job) = running.job.clone() else {
            self.outcome = Some(Outcome::Hint(Hint::Starting));
            return None;
        };
        if running.cancelling {
            return None;
        }
        running.cancelling = true;
        Some(Command::Stop(job))
    }

    /// What the service said when the restore was begun: the job, or why not.
    pub fn started(&mut self, pin: &Pin, read: Result<String, Failure>) {
        let Some(running) = self.running.as_mut().filter(|r| &r.pin == pin) else {
            return;
        };
        match read {
            Ok(job) => running.job = Some(job),
            Err(failure) => {
                self.running = None;
                self.outcome = Some(Outcome::Failed(failure));
            }
        }
    }

    /// What the service said of the job when it was asked. An answer for another restore is not ours.
    pub fn polled(&mut self, job: &str, read: Result<Status, Failure>) {
        let Some(running) = self
            .running
            .as_mut()
            .filter(|r| r.job.as_deref() == Some(job))
        else {
            return;
        };
        let name = running.pin.name.clone();
        let status = match read {
            Ok(status) => status,
            Err(Failure::Missing) => return self.end(Outcome::Lost { name }),
            Err(failure) => {
                running.misses += 1;
                if running.misses >= MOST_MISSES {
                    self.end(Outcome::Failed(failure));
                }
                return;
            }
        };
        running.misses = 0;
        (running.files, running.bytes) = (status.files, status.bytes);
        match status.state {
            JobState::Running => {}
            JobState::Cancelling => running.cancelling = true,
            JobState::Done(delivered) => self.end(Outcome::Done { name, delivered }),
            JobState::Cancelled => self.end(Outcome::Stopped { name }),
            JobState::Failed(Failure::Failed) if running.cancelling => {
                self.end(Outcome::StopNotConfirmed { name });
            }
            JobState::Failed(failure) => self.end(Outcome::Failed(failure)),
        }
    }

    /// What the service said when it was told to stop. The state itself comes with the next look.
    pub fn stopped(&mut self, job: &str, read: Result<(), Failure>) {
        let Some(running) = self
            .running
            .as_mut()
            .filter(|r| r.job.as_deref() == Some(job))
        else {
            return;
        };
        match read {
            Ok(()) => {}
            Err(Failure::Missing) => {
                let name = running.pin.name.clone();
                self.end(Outcome::Lost { name });
            }
            Err(failure) => {
                running.cancelling = false;
                self.outcome = Some(Outcome::Failed(failure));
            }
        }
    }

    fn end(&mut self, outcome: Outcome) {
        self.running = None;
        self.outcome = Some(outcome);
    }
}

#[cfg(test)]
mod tests;
