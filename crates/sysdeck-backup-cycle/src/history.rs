//! What a run leaves for the schedule: one record per source, written at the end of **every**
//! run, the manual ones too (`docs/design/backups.md`, "The calendar").

use sysdeck_backup_snap::Source;

use crate::{Paths, Ran};

/// Writes the record of a run that began. A record that cannot be written is told and nothing
/// else: the backup is made, and losing the note must not turn a good run into a bad one.
pub fn remember(paths: &Paths, source: &Source, now: u64, ran: &Ran) {
    let Some(outcome) = ran.outcome else {
        return;
    };
    if let Err(why) = sysdeck_backup_state::record_of(&paths.history, source, now, outcome) {
        eprintln!("the record of the run could not be written ({why:?})");
    }
}
