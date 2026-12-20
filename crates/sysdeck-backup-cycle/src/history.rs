//! What a run leaves for the schedule: one record per volume, written at the end of **every**
//! run, the manual ones too (`docs/design/backups.md`, "The calendar").

use sysdeck_backup_snap::{Cause, Copied, CopyFailure, Report, State};
use sysdeck_backup_state::Outcome;
use sysdeck_backup_wire::CycleRequest;

use crate::Paths;

/// How a run that began ended, for the calendar. `Done` only when a copy was really made: a trial
/// ends `Done` and copied nothing, which is no backup, and the record says nothing of it. A
/// repository that another run holds is `Busy`, which is not a failure of the backup.
pub fn outcome_of(report: &Report) -> Option<Outcome> {
    match (report.end, &report.copied) {
        (State::Done, Copied::Snapshot(_)) => Some(Outcome::Done),
        (State::Done, Copied::Nothing) => None,
        _ if report.cause == Some(Cause::Copy(CopyFailure::Busy)) => Some(Outcome::Busy),
        _ => Some(Outcome::Failed),
    }
}

/// Writes the record of a run that began. A record that cannot be written is told and nothing
/// else: the backup is made, and losing the note must not turn a good run into a bad one.
pub fn remember(paths: &Paths, request: &CycleRequest, now: u64, report: &Report) {
    let Some(outcome) = outcome_of(report) else {
        return;
    };
    if let Err(why) =
        sysdeck_backup_state::record(&paths.history, &request.vg, &request.lv, now, outcome)
    {
        eprintln!("the record of the run could not be written ({why:?})");
    }
}
