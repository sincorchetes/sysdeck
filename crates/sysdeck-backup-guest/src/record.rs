//! What the last pass of the unit that freezes guests left, for whoever tells the user: a file in the
//! `StateDirectory=` of the unit, `last`. It is the answer to "was this copy of the machines
//! application-consistent?", which the schedule (one record for each volume) has no place for.
//!
//! ```text
//! at=1766448000
//! 5d1c3a6e-0b0a-4e5b-9b61-7a2f3c0e8d11 frozen
//! 7a2f3c0e-8d11-4e5b-9b61-5d1c3a6e0b0a crash_agent_unavailable
//! ```
//!
//! Only the last pass is kept. Nothing here reaches the `Summary` of the service: the panel gets a
//! line of its own.

use crate::{
    codec::{CodecError, plain, seconds, uuid, wrong},
    plan::{Action, Cause, Skipped},
    wanted::MAX_DOMAINS,
};
use sysdeck_libvirt::DomainUuid;

/// 64 lines of at most 62 bytes, and the first.
pub const MAX_RECORD_BYTES: usize = 8 * 1024;

/// Why a machine was not frozen: what the plan found, and what happened when it tried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Missing,
    Changed,
    Unplaced,
    Partial,
    /// The agent was missing or did not answer.
    AgentUnavailable,
    /// The call timed out: it **may** have frozen the guest, and it was thawed anyway.
    TimedOut,
    /// Libvirt or the agent failed in another way.
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Frozen {
        partial: bool,
    },
    Skipped(Skipped),
    /// Not frozen, and the run went on.
    CrashConsistent(Why),
    /// Not frozen, and the run stopped.
    Aborted(Why),
    /// It was frozen and **could not be thawed**: somebody has to look.
    ThawFailed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// Unix seconds when the pass ended.
    pub at: u64,
    pub machines: Vec<(DomainUuid, Outcome)>,
}

impl From<Cause> for Why {
    fn from(cause: Cause) -> Self {
        match cause {
            Cause::Missing => Self::Missing,
            Cause::Changed => Self::Changed,
            Cause::Unplaced => Self::Unplaced,
            Cause::Partial => Self::Partial,
        }
    }
}

impl From<Action> for Outcome {
    /// What the plan alone says; the unit changes it for what happened when it tried.
    fn from(action: Action) -> Self {
        match action {
            Action::Freeze { partial } => Self::Frozen { partial },
            Action::Skip(skipped) => Self::Skipped(skipped),
            Action::CrashConsistent(cause) => Self::CrashConsistent(cause.into()),
            Action::Abort(cause) => Self::Aborted(cause.into()),
        }
    }
}

const WHYS: [(Why, &str); 7] = [
    (Why::Missing, "missing"),
    (Why::Changed, "changed"),
    (Why::Unplaced, "unplaced"),
    (Why::Partial, "partial"),
    (Why::AgentUnavailable, "agent_unavailable"),
    (Why::TimedOut, "timed_out"),
    (Why::Failed, "failed"),
];

fn why_word(why: Why) -> &'static str {
    WHYS.iter()
        .find(|(each, _)| *each == why)
        .map_or("failed", |(_, word)| word)
}

impl Outcome {
    fn word(self) -> String {
        match self {
            Self::Frozen { partial: false } => "frozen".to_owned(),
            Self::Frozen { partial: true } => "frozen_partial".to_owned(),
            Self::Skipped(Skipped::NotRunning) => "skipped_not_running".to_owned(),
            Self::Skipped(Skipped::NothingOnTheRun) => "skipped_nothing_on_run".to_owned(),
            Self::CrashConsistent(why) => format!("crash_{}", why_word(why)),
            Self::Aborted(why) => format!("abort_{}", why_word(why)),
            Self::ThawFailed => "thaw_failed".to_owned(),
        }
    }

    fn parse(word: &str) -> Option<Self> {
        let why = |rest: &str| {
            WHYS.iter()
                .find(|(_, text)| *text == rest)
                .map(|(why, _)| *why)
        };
        match word {
            "frozen" => Some(Self::Frozen { partial: false }),
            "frozen_partial" => Some(Self::Frozen { partial: true }),
            "skipped_not_running" => Some(Self::Skipped(Skipped::NotRunning)),
            "skipped_nothing_on_run" => Some(Self::Skipped(Skipped::NothingOnTheRun)),
            "thaw_failed" => Some(Self::ThawFailed),
            other => match (other.strip_prefix("crash_"), other.strip_prefix("abort_")) {
                (Some(rest), _) => why(rest).map(Self::CrashConsistent),
                (_, Some(rest)) => why(rest).map(Self::Aborted),
                _ => None,
            },
        }
    }
}

impl Record {
    pub fn render(&self) -> String {
        let mut text = format!("at={}\n", self.at);
        for (uuid, outcome) in &self.machines {
            text.push_str(&format!("{uuid} {}\n", outcome.word()));
        }
        text
    }

    pub fn parse(text: &str) -> Result<Self, CodecError> {
        plain(text, MAX_RECORD_BYTES)?;
        let mut lines = text.lines();
        let at = lines
            .next()
            .and_then(|line| line.strip_prefix("at="))
            .and_then(seconds)
            .ok_or_else(|| wrong(1, "at=<seconds>"))?;
        let mut machines: Vec<(DomainUuid, Outcome)> = Vec::new();
        for (index, line) in lines.enumerate() {
            let number = index + 2;
            let (word, outcome) = line
                .split_once(' ')
                .ok_or_else(|| wrong(number, "a uuid and what became of it"))?;
            let uuid = uuid(word).ok_or_else(|| wrong(number, "a uuid in lower case"))?;
            let outcome =
                Outcome::parse(outcome).ok_or_else(|| wrong(number, "a known outcome"))?;
            if machines.iter().any(|(seen, _)| *seen == uuid) {
                return Err(wrong(number, "a machine twice"));
            }
            if machines.len() == MAX_DOMAINS {
                return Err(CodecError::TooManyLines);
            }
            machines.push((uuid, outcome));
        }
        Ok(Self { at, machines })
    }

    /// Something that somebody should look at: a guest left frozen, or one that was not frozen
    /// because it was told to stop the run.
    pub fn needs_attention(&self) -> bool {
        self.machines
            .iter()
            .any(|(_, outcome)| matches!(outcome, Outcome::ThawFailed | Outcome::Aborted(_)))
    }
}

#[cfg(test)]
mod tests;
