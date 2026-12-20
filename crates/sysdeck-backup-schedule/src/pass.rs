//! One pass over the list of volumes.

use std::path::Path;

use sysdeck_backup_snap::{LvmName, VolumeList};
use sysdeck_backup_state::{Due, Outcome, Profile, due, read, record};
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

fn note(history: &Path, vg: &LvmName, lv: &LvmName, now: u64, outcome: Outcome) {
    if let Err(why) = record(history, vg, lv, now, outcome) {
        eprintln!("the record of an attempt could not be written ({why:?})");
    }
}

/// For each volume, in the order of the list and **one at a time**: is a copy due? then is the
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
    for (vg, lv) in volumes.iter() {
        let state = read(history, vg, lv).ok().flatten().unwrap_or_default();
        if matches!(due(now(), &state, profile), Due::NotYet { .. }) {
            summary.not_due += 1;
            continue;
        }
        match destination.reach() {
            Ok(Reach::Reachable) => {}
            Ok(Reach::Offline) => {
                summary.offline += 1;
                note(history, vg, lv, now(), Outcome::Offline);
                continue;
            }
            Ok(Reach::Wrong) => {
                summary.failed += 1;
                note(history, vg, lv, now(), Outcome::Wrong);
                continue;
            }
            Err(_) => {
                summary.failed += 1;
                note(history, vg, lv, now(), Outcome::Failed);
                continue;
            }
        }
        match cycles.run(vg, lv) {
            Ran::Done => summary.done += 1,
            Ran::Failed => summary.failed += 1,
            Ran::Lost | Ran::NotBegun => {
                summary.failed += 1;
                note(history, vg, lv, now(), Outcome::Failed);
            }
            Ran::Busy => {
                summary.busy += 1;
                note(history, vg, lv, now(), Outcome::Busy);
            }
        }
    }
    summary
}
