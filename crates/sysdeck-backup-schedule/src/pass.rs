//! One pass over the list of sources.

use std::path::Path;

use sysdeck_backup_snap::{Source, VolumeList};
use sysdeck_backup_state::{Due, Outcome, Profile, due, read_of, record_of};
use sysdeck_backup_wire::Reach;

use crate::world::{Cycles, Destination, Ran};

/// What a pass did, in counts: this is what the journal says, and the volumes' names are not in it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Summary {
    pub not_due: u32,
    pub done: u32,
    /// The destination is not there: a skip, not a failure.
    pub offline: u32,
    pub busy: u32,
    /// A run that ended badly, a repository that is another one, a destination that could not be
    /// told. The program ends with a status that systemd shows as failed.
    pub failed: u32,
}

impl Summary {
    pub fn is_clean(&self) -> bool {
        self.failed == 0
    }
}

fn note(history: &Path, source: &Source, now: u64, outcome: Outcome) {
    if let Err(why) = record_of(history, source, now, outcome) {
        eprintln!("the record of an attempt could not be written ({why:?})");
    }
}

/// For each source (a volume or a dataset), in the order of the list and **one at a time**: is a copy due? then is the
/// destination there? then a run. The destination is asked again for each volume, because the
/// run before it may have taken hours. `now` is read each time, for the same reason.
pub fn pass(
    volumes: &VolumeList,
    profile: &Profile,
    history: &Path,
    now: &mut impl FnMut() -> u64,
    destination: &mut impl Destination,
    cycles: &mut impl Cycles,
) -> Summary {
    let mut summary = Summary::default();
    for source in volumes.sources() {
        let state = read_of(history, source).ok().flatten().unwrap_or_default();
        if matches!(due(now(), &state, profile), Due::NotYet { .. }) {
            summary.not_due = summary.not_due.saturating_add(1);
            continue;
        }
        match destination.reach() {
            Ok(Reach::Reachable) => {}
            Ok(Reach::Offline) => {
                summary.offline = summary.offline.saturating_add(1);
                note(history, source, now(), Outcome::Offline);
                continue;
            }
            Ok(Reach::Wrong) => {
                summary.failed = summary.failed.saturating_add(1);
                note(history, source, now(), Outcome::Wrong);
                continue;
            }
            Err(_) => {
                summary.failed = summary.failed.saturating_add(1);
                note(history, source, now(), Outcome::Failed);
                continue;
            }
        }
        match cycles.run(source) {
            Ran::Done => summary.done = summary.done.saturating_add(1),
            Ran::Failed => summary.failed = summary.failed.saturating_add(1),
            Ran::Lost | Ran::NotBegun => {
                summary.failed = summary.failed.saturating_add(1);
                note(history, source, now(), Outcome::Failed);
            }
            Ran::Busy => {
                summary.busy = summary.busy.saturating_add(1);
                note(history, source, now(), Outcome::Busy);
            }
        }
    }
    summary
}
