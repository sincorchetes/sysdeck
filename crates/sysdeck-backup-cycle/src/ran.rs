//! How a run ended, in the words that both layers share: what the unit tells the journal, what the
//! other end hears (`END state=...`) and what the calendar is told. The two layers keep their own
//! reports, which say more; this is what leaves the driver.

use sysdeck_backup_btrfs::Cause as BtrfsCause;
use sysdeck_backup_snap::{Copied, CopyFailure, Report, State};
use sysdeck_backup_state::Outcome;
use sysdeck_backup_zfs::Cause as ZfsCause;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ran {
    pub end: State,
    pub copied: Copied,
    /// Why it did not end well, as a word of the code (never a name from the system).
    pub cause: Option<String>,
    /// What it could not give back.
    pub left: usize,
    /// What the calendar is told, if anything: a trial says nothing.
    pub outcome: Option<Outcome>,
}

/// `Done` only when a copy was really made: a trial ends `Done` and copied nothing, which is no
/// backup. A repository that another run holds is `Busy`, which is not a failure of the backup.
fn outcome(end: State, copied: &Copied, busy: bool) -> Option<Outcome> {
    match (end, copied) {
        (State::Done, Copied::Snapshot(_)) => Some(Outcome::Done),
        (State::Done, Copied::Nothing) => None,
        _ if busy => Some(Outcome::Busy),
        _ => Some(Outcome::Failed),
    }
}

impl Ran {
    pub fn of_lvm(report: &Report) -> Self {
        let busy = report.cause == Some(sysdeck_backup_snap::Cause::Copy(CopyFailure::Busy));
        Self {
            end: report.end,
            copied: report.copied.clone(),
            cause: report.cause.map(|c| format!("{c:?}")),
            left: report.left.len(),
            outcome: outcome(report.end, &report.copied, busy),
        }
    }

    /// `Done` when it made what it was asked and left nothing; `Aborted` when it failed and gave
    /// everything back; `Dirty` when something it made is still there, which the sweep takes.
    pub fn of_zfs(report: &sysdeck_backup_zfs::Report) -> Self {
        let result = match &report.outcome {
            Ok(copied) => Ok(copied.clone()),
            Err(cause) => Err(Failure {
                word: format!("{cause:?}"),
                busy: *cause == ZfsCause::Copy(CopyFailure::Busy),
            }),
        };
        Self::settled(result, report.left.len())
    }

    /// The same words for a run on a subvolume.
    pub fn of_btrfs(report: &sysdeck_backup_btrfs::Report) -> Self {
        let result = match &report.outcome {
            Ok(copied) => Ok(copied.clone()),
            Err(cause) => Err(Failure {
                word: format!("{cause:?}"),
                busy: *cause == BtrfsCause::Copy(CopyFailure::Busy),
            }),
        };
        Self::settled(result, report.left.len())
    }

    fn settled(result: Result<Copied, Failure>, left: usize) -> Self {
        let end = match (&result, left == 0) {
            (Ok(_), true) => State::Done,
            (Err(_), true) => State::Aborted,
            (_, false) => State::Dirty,
        };
        let copied = match (&result, end) {
            (Ok(copied), State::Done) => copied.clone(),
            _ => Copied::Nothing,
        };
        let busy = matches!(&result, Err(Failure { busy: true, .. }));
        Self {
            end,
            outcome: outcome(end, &copied, busy),
            copied,
            cause: result.err().map(|failure| failure.word),
            left,
        }
    }
}

/// Why a run on a dataset or a subvolume did not make its copy, as a word of the code.
struct Failure {
    word: String,
    busy: bool,
}
