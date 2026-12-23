//! What the unit that freezes guests last did with each machine, for whoever tells the user: a file in
//! the `StateDirectory=` of the unit, `last`. It is the answer to "was the copy of this machine
//! application-consistent?", which the schedule (one record for each volume) has no place for.
//!
//! ```text
//! 5d1c3a6e-0b0a-4e5b-9b61-7a2f3c0e8d11 frozen 1766448000
//! 7a2f3c0e-8d11-4e5b-9b61-5d1c3a6e0b0a crash_agent_unavailable 1766448010
//! ```
//!
//! One line for each machine, with the time of the pass that told it, in the order of the uuids. A run
//! is of **one volume**, so a run that does not touch a machine must not hide what an earlier one
//! said of it: the record is **merged** by machine ([`Record::merge`]). Nothing here reaches the
//! `Summary` of the service: the panel gets a line of its own.

use crate::{
    codec::{CodecError, plain, seconds, uuid, wrong},
    plan::{Action, Cause, Skipped},
    wanted::MAX_DOMAINS,
};
use sysdeck_libvirt::DomainUuid;

/// 64 lines of at most 83 bytes.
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

/// What the unit last did with each machine, and when. In the order of the uuids, each one once.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Record {
    /// The machine, what became of it, and the unix second of the pass that told it.
    pub machines: Vec<(DomainUuid, Outcome, u64)>,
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

impl Why {
    /// The word of the record and of the socket: `agent_unavailable`, `timed_out`...
    pub fn word(self) -> &'static str {
        why_word(self)
    }

    /// The inverse of [`Why::word`]: only the exact word.
    pub fn parse(word: &str) -> Option<Self> {
        WHYS.iter()
            .find(|(_, each)| *each == word)
            .map(|(why, _)| *why)
    }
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
        self.machines
            .iter()
            .map(|(uuid, outcome, at)| format!("{uuid} {} {at}\n", outcome.word()))
            .collect()
    }

    /// Strictly: three words with one space between them, the uuids in lower case and in order, none
    /// twice, and a time in plain digits. An empty text is an empty record.
    pub fn parse(text: &str) -> Result<Self, CodecError> {
        plain(text, MAX_RECORD_BYTES)?;
        let mut machines: Vec<(DomainUuid, Outcome, u64)> = Vec::new();
        for (index, line) in text.lines().enumerate() {
            let number = index + 1;
            let words: Vec<&str> = line.split(' ').collect();
            let [word, outcome, at] = words.as_slice() else {
                return Err(wrong(number, "a uuid, what became of it and a time"));
            };
            let uuid = uuid(word).ok_or_else(|| wrong(number, "a uuid in lower case"))?;
            let outcome =
                Outcome::parse(outcome).ok_or_else(|| wrong(number, "a known outcome"))?;
            let at = seconds(at).ok_or_else(|| wrong(number, "a time in plain digits"))?;
            if machines.last().is_some_and(|(last, _, _)| uuid <= *last) {
                return Err(wrong(number, "the uuids in order, each once"));
            }
            if machines.len() == MAX_DOMAINS {
                return Err(CodecError::TooManyLines);
            }
            machines.push((uuid, outcome, at));
        }
        Ok(Self { machines })
    }

    /// The record after a pass at `now` that said `pass`, for the machines of `profile`.
    ///
    /// A machine that the pass **acted on** takes the word of the pass and its time. One that the pass
    /// found to have nothing on this run (`skipped_nothing_on_run`) keeps what it had: that run was
    /// of another volume. A machine that is not in the profile any more goes, and one that is not in
    /// the pass keeps its line.
    pub fn merge(&self, pass: &[(DomainUuid, Outcome)], now: u64, profile: &[DomainUuid]) -> Self {
        let mut machines: Vec<(DomainUuid, Outcome, u64)> = Vec::new();
        for uuid in profile.iter().take(MAX_DOMAINS) {
            if machines.iter().any(|(seen, _, _)| seen == uuid) {
                continue;
            }
            let told = pass
                .iter()
                .find(|(who, outcome)| {
                    who == uuid && *outcome != Outcome::Skipped(Skipped::NothingOnTheRun)
                })
                .map(|(_, outcome)| (*uuid, *outcome, now));
            let kept = || {
                self.machines
                    .iter()
                    .find(|(who, _, _)| who == uuid)
                    .copied()
            };
            if let Some(line) = told.or_else(kept) {
                machines.push(line);
            }
        }
        machines.sort_by_key(|(uuid, _, _)| *uuid);
        Self { machines }
    }

    /// Something that somebody should look at: a guest left frozen, or one that was not frozen
    /// because it was told to stop the run.
    pub fn needs_attention(&self) -> bool {
        self.machines
            .iter()
            .any(|(_, outcome, _)| matches!(outcome, Outcome::ThawFailed | Outcome::Aborted(_)))
    }
}

#[cfg(test)]
mod tests;
