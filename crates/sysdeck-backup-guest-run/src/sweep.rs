//! What a dead run left, taken when the unit starts and when it stops. A guest that is left frozen
//! stays frozen until somebody thaws it, so this is the last of the three things that thaw (the
//! connection that closes and the clock of the unit are the others).
//!
//! Only names of the form `<run id>.frozen`, `.lock`, `.frozen.new` and `.frozen.unreadable` are ever
//! touched; any other name in the folder is not ours. The report is **counts**, never a name.

use std::collections::BTreeMap;
use std::fmt;

use sysdeck_backup_snap::RunId;
use sysdeck_libvirt::{DomainUuid, GuestFault, HvError, Hypervisor};

use crate::{
    journal::{FROZEN, Journal, LOCK, file},
    statedir::{FsError, StateDir},
};

/// More entries than this in the folder of a unit that holds a few files at a time is not a folder to
/// sweep: the sweep says so and does nothing.
pub const MAX_ENTRIES: usize = 512;
/// The journals that could not be read are kept to be looked at, and no more than this many.
pub const MAX_UNREADABLE: usize = 16;

const TEMPORARY: &str = "frozen.new";
const UNREADABLE: &str = "frozen.unreadable";

/// What a sweep did, as counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Report {
    /// Machines that were thawed, or had nothing to thaw.
    pub thawed: usize,
    /// Journals of runs that are alive, left alone.
    pub kept_alive: usize,
    /// Machines that could not be thawed, and runs that could not be asked about.
    pub failed: usize,
    /// Journals that could not be read, all the machines of the profile thawed, kept apart.
    pub unreadable_moved: usize,
    /// Journals that could not be read and are still where they were: the profile could not be read,
    /// or a machine of it could not be thawed.
    pub unreadable_kept: usize,
    /// Kept journals dropped for being more than [`MAX_UNREADABLE`].
    pub unreadable_dropped: usize,
    /// Temporaries and locks of dead runs removed.
    pub removed: usize,
}

impl Report {
    /// Nothing is left frozen or unexplained.
    pub fn clean(&self) -> bool {
        self.failed == 0 && self.unreadable_kept == 0
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "thawed={} kept_alive={} failed={} unreadable_moved={} unreadable_kept={} unreadable_dropped={} removed={}",
            self.thawed,
            self.kept_alive,
            self.failed,
            self.unreadable_moved,
            self.unreadable_kept,
            self.unreadable_dropped,
            self.removed
        )
    }
}

#[derive(Default)]
struct Present {
    frozen: bool,
    lock: bool,
    temporary: bool,
}

/// `<16 hex digits>.<what>` and nothing else.
fn classify(name: &str) -> Option<(RunId, &str)> {
    let (id, what) = name.split_once('.')?;
    let run = RunId::parse(id).ok()?;
    [FROZEN, LOCK, TEMPORARY, UNREADABLE]
        .contains(&what)
        .then_some((run, what))
}

/// A machine is **done** when it is thawed, when there is no guest to thaw, or when there is no such
/// machine: nothing is frozen in any of the three.
pub(crate) fn thawed<H: Hypervisor + ?Sized>(hv: &H, uuid: DomainUuid) -> bool {
    match hv.thaw_guest(uuid) {
        Ok(_) | Err(HvError::Guest(GuestFault::NotRunning) | HvError::NotFound) => true,
        Err(_) => false,
    }
}

/// Thaws the machines, and says which could not be.
fn thaw_all<H: Hypervisor + ?Sized>(hv: &H, machines: &[DomainUuid]) -> Vec<DomainUuid> {
    machines
        .iter()
        .copied()
        .filter(|uuid| !thawed(hv, *uuid))
        .collect()
}

/// Sweeps the folder. `profile` is the machines of `backup-guests`, or `None` if it could not be read.
/// `Err` only if the folder cannot be listed.
pub fn sweep<H: Hypervisor + ?Sized>(
    dir: &StateDir,
    hv: &H,
    profile: Option<&[DomainUuid]>,
) -> Result<Report, FsError> {
    let mut runs: BTreeMap<RunId, Present> = BTreeMap::new();
    let mut unreadable: Vec<RunId> = Vec::new();
    for name in dir.names(MAX_ENTRIES)? {
        match classify(&name) {
            Some((run, FROZEN)) => runs.entry(run).or_default().frozen = true,
            Some((run, LOCK)) => runs.entry(run).or_default().lock = true,
            Some((run, TEMPORARY)) => runs.entry(run).or_default().temporary = true,
            Some((run, _)) => unreadable.push(run),
            None => {}
        }
    }
    let mut report = Report::default();
    for (run, present) in runs {
        let sweeper = Run {
            dir,
            hv,
            profile,
            run,
        };
        if sweeper.sweep(&present, &mut report) {
            unreadable.push(run);
        }
    }
    drop_the_oldest(dir, unreadable, &mut report);
    Ok(report)
}

struct Run<'a, H: ?Sized> {
    dir: &'a StateDir,
    hv: &'a H,
    profile: Option<&'a [DomainUuid]>,
    run: RunId,
}

impl<H: Hypervisor + ?Sized> Run<'_, H> {
    /// Gives `true` if the journal of the run was moved apart as unreadable.
    fn sweep(&self, present: &Present, report: &mut Report) -> bool {
        match self.dir.is_locked(&file(self.run, LOCK)) {
            Ok(true) => {
                report.kept_alive = report
                    .kept_alive
                    .saturating_add(usize::from(present.frozen));
                return false;
            }
            Ok(false) => {}
            Err(_) => {
                report.failed = report.failed.saturating_add(1);
                return false;
            }
        }
        let (still_frozen, moved) = if present.frozen {
            self.settle(report)
        } else {
            (false, false)
        };
        if present.temporary {
            report.removed = report.removed.saturating_add(usize::from(
                self.dir.remove(&file(self.run, TEMPORARY)).is_ok(),
            ));
        }
        if present.lock && !still_frozen {
            report.removed = report
                .removed
                .saturating_add(usize::from(self.dir.remove(&file(self.run, LOCK)).is_ok()));
        }
        moved
    }

    /// `(a journal is still there, it was moved apart)`.
    fn settle(&self, report: &mut Report) -> (bool, bool) {
        let journal = Journal::new(self.dir, self.run);
        match journal.read() {
            Ok(None) => (false, false),
            Ok(Some(machines)) => (self.listed(&journal, &machines, report), false),
            Err(_) => self.unreadable(report),
        }
    }

    /// The machines that the journal names. What could not be thawed stays, and only that.
    fn listed(&self, journal: &Journal<'_>, machines: &[DomainUuid], report: &mut Report) -> bool {
        let left = thaw_all(self.hv, machines);
        report.thawed = report
            .thawed
            .saturating_add(machines.len().saturating_sub(left.len()));
        report.failed = report.failed.saturating_add(left.len());
        // An empty list removes the file; a list that is shorter is written whole again.
        journal.record(&left).is_err() || !left.is_empty()
    }

    /// A journal that cannot be believed: nothing says which machines it named, so **all those of the
    /// profile** are thawed (thawing what is not frozen is no error), and then it is kept apart.
    fn unreadable(&self, report: &mut Report) -> (bool, bool) {
        let Some(profile) = self.profile else {
            report.unreadable_kept = report.unreadable_kept.saturating_add(1);
            return (true, false);
        };
        let left = thaw_all(self.hv, profile);
        report.thawed = report
            .thawed
            .saturating_add(profile.len().saturating_sub(left.len()));
        report.failed = report.failed.saturating_add(left.len());
        let moved = left.is_empty()
            && self
                .dir
                .rename(&file(self.run, FROZEN), &file(self.run, UNREADABLE))
                .is_ok();
        if moved {
            report.unreadable_moved = report.unreadable_moved.saturating_add(1);
        } else {
            report.unreadable_kept = report.unreadable_kept.saturating_add(1);
        }
        (!moved, moved)
    }
}

/// Keeps the newest [`MAX_UNREADABLE`] journals that could not be read (the run ids grow).
fn drop_the_oldest(dir: &StateDir, mut kept: Vec<RunId>, report: &mut Report) {
    kept.sort();
    kept.dedup();
    let extra = kept.len().saturating_sub(MAX_UNREADABLE);
    for run in kept.into_iter().take(extra) {
        report.unreadable_dropped = report
            .unreadable_dropped
            .saturating_add(usize::from(dir.remove(&file(run, UNREADABLE)).is_ok()));
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tests_unreadable;
