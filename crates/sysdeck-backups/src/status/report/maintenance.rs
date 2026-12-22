//! The line of `Status` that says how the maintenance of the repository stands. **It comes from another
//! program**, so it is read as strictly as the rest: exactly the four fields in their order, one space between
//! them, a word of the closed lists and a time that is plain digits, or the whole line is refused (and counted
//! with the others that were not understood). The state is the one thing that may be a word this panel does not
//! know: it is `Unknown`, never one of the known ones.
//!
//! ```text
//! maintenance state=<none|ok|interrupted|failed|stale|unreadable> at=<time|-> check=<ok|failed|-> restore=<ok|failed|->
//! ```

use super::{field, time};

/// How the maintenance stands (`sysdeck_backupd::calendar::maintenance_line`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaintenanceState {
    /// No round has left a word, and none is expected yet.
    None,
    /// The last round that ran went well.
    Ok,
    /// The last round was cut by the disk or the destination going away.
    Interrupted,
    /// The check or the restore test found the data bad, or a guard stopped the round.
    Failed,
    /// No round has run for two weeks.
    Stale,
    /// What the last round left cannot be read.
    Unreadable,
    /// A word that this panel does not know.
    Unknown,
}

impl MaintenanceState {
    pub fn from_word(word: &str) -> Self {
        match word {
            "none" => Self::None,
            "ok" => Self::Ok,
            "interrupted" => Self::Interrupted,
            "failed" => Self::Failed,
            "stale" => Self::Stale,
            "unreadable" => Self::Unreadable,
            _ => Self::Unknown,
        }
    }

    /// The word of the catalog for it.
    pub fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Ok => "ok",
            Self::Interrupted => "interrupted",
            Self::Failed => "failed",
            Self::Stale => "stale",
            Self::Unreadable => "unreadable",
            Self::Unknown => "unknown",
        }
    }
}

/// What a step of the last round said, if it ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Ok,
    Failed,
    /// It did not run, or there is no round to say it.
    NotRun,
}

impl Verdict {
    fn from_word(word: &str) -> Option<Self> {
        match word {
            "ok" => Some(Self::Ok),
            "failed" => Some(Self::Failed),
            "-" => Some(Self::NotRun),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Maintenance {
    pub state: MaintenanceState,
    /// When the last round that left a word ended, in seconds of the wall clock.
    pub at: Option<u64>,
    pub check: Verdict,
    pub restore: Verdict,
}

/// The four fields after the word `maintenance`, or `None` for anything that the service would not say.
pub(super) fn read(fields: &str) -> Option<Maintenance> {
    let mut tokens = fields.split(' ');
    let state = MaintenanceState::from_word(field(tokens.next(), "state")?);
    let at = time(field(tokens.next(), "at")?)?;
    let check = Verdict::from_word(field(tokens.next(), "check")?)?;
    let restore = Verdict::from_word(field(tokens.next(), "restore")?)?;
    tokens.next().is_none().then_some(Maintenance {
        state,
        at,
        check,
        restore,
    })
}
