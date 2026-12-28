//! The sweep: what a run killed in the middle, or a cleanup that failed, left behind. It goes by
//! the **live system**, never by the journal: a snapshot is removed only if it has the exact name
//! **and** our tag, its run is not alive, it is not mounted anywhere but where a run of ours mounts
//! it, and read again right before the removal it is still the same volume (the uuid). The
//! journal is only housekeeping here: an entry is cleared once nothing of its run is left, and a
//! forged or flooded journal can make the sweep do nothing but look.

use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::{
    cycle::Config,
    error::RunnerError,
    inventory::{Inventory, Liveness, Seen},
    name::{LvmName, PREFIX, RunId, SnapshotName},
    report::{Leftover, Resource},
    runner::{Journal, SnapshotRunner},
    volume::SnapRef,
};

/// More volumes than this is refused whole: a listing that big is not a listing of ours.
pub const MAX_SEEN: usize = 4096;
/// Journal entries looked at in one sweep; the rest wait for the next.
pub const MAX_JOURNALS: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SweepError {
    /// The volumes could not be listed: nothing was touched.
    Inventory(RunnerError),
    TooMany,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    /// Its run is alive.
    Live,
    /// It could not be told whether its run is alive.
    Unknown,
    /// Mounted somewhere a run of ours does not mount: not ours to unmount.
    MountedElsewhere,
    /// Read again before the removal, it was not the same volume, or was mounted again.
    Changed,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SweepReport {
    pub removed: Vec<SnapshotName>,
    pub unmounted: Vec<PathBuf>,
    pub kept: Vec<(SnapshotName, Kept)>,
    pub failed: Vec<Leftover>,
    /// Names with our prefix but no tag, or our tag with another name: never touched, shown.
    pub lookalikes: Vec<LvmName>,
    pub journals_cleared: usize,
    pub journals_ignored: usize,
}

impl SweepReport {
    /// Nothing is left that the sweep could not deal with.
    pub fn is_clean(&self) -> bool {
        self.kept.is_empty() && self.failed.is_empty()
    }
}

enum Class {
    Foreign,
    Lookalike,
    Ours(SnapshotName),
}

fn classify(seen: &Seen) -> Class {
    match SnapshotName::parse(seen.lv.as_str()) {
        Ok(name) if seen.tagged => Class::Ours(name),
        Ok(_) => Class::Lookalike,
        Err(_) if seen.tagged || seen.lv.as_str().starts_with(PREFIX) => Class::Lookalike,
        Err(_) => Class::Foreign,
    }
}

pub struct Sweeper<'a, R, J, L> {
    pub config: &'a Config,
    pub runner: &'a mut R,
    pub journal: &'a mut J,
    pub live: &'a mut L,
}

impl<R: SnapshotRunner + Inventory, J: Journal, L: Liveness> Sweeper<'_, R, J, L> {
    pub fn sweep(&mut self) -> Result<SweepReport, SweepError> {
        let seen = self.runner.list().map_err(SweepError::Inventory)?;
        if seen.len() > MAX_SEEN {
            return Err(SweepError::TooMany);
        }
        let mut report = SweepReport::default();
        let mut unresolved = BTreeSet::new();
        for item in &seen {
            match classify(item) {
                Class::Foreign => {}
                Class::Lookalike => report.lookalikes.push(item.lv.clone()),
                Class::Ours(name) => {
                    let run = name.run();
                    if !self.deal_with(item, name, &mut report) {
                        unresolved.insert(run);
                    }
                }
            }
        }
        self.tidy_journals(&unresolved, &mut report);
        Ok(report)
    }

    /// `true` when nothing of this snapshot is left.
    fn deal_with(&mut self, item: &Seen, name: SnapshotName, report: &mut SweepReport) -> bool {
        if !self.idle(&name, report) {
            return false;
        }
        if let Some(at) = &item.mounted_at {
            if *at != self.config.run_dir.join(name.run().to_string()) {
                report.kept.push((name, Kept::MountedElsewhere));
                return false;
            }
            match self.runner.unmount(at) {
                Ok(()) | Err(RunnerError::Gone) => report.unmounted.push(at.clone()),
                Err(why) => return fail(report, Resource::Mount(at.clone()), why),
            }
        }
        let again = match self.runner.find(&item.vg, &item.lv) {
            Ok(Some(again)) => again,
            Ok(None) => return true,
            Err(why) => return fail(report, Resource::Snapshot(name), why),
        };
        let same = again.uuid == item.uuid && again.tagged && again.mounted_at.is_none();
        if !same {
            report.kept.push((name, Kept::Changed));
            return false;
        }
        if !self.idle(&name, report) {
            return false;
        }
        let snap = SnapRef {
            vg: item.vg.clone(),
            name: name.clone(),
            uuid: item.uuid.clone(),
        };
        match self.runner.remove(&snap) {
            Ok(()) => {
                report.removed.push(name);
                true
            }
            Err(RunnerError::Gone) => true,
            Err(why) => fail(report, Resource::Snapshot(name), why),
        }
    }

    /// Whether its run is gone; if it is alive, or cannot be told, the snapshot is kept.
    fn idle(&mut self, name: &SnapshotName, report: &mut SweepReport) -> bool {
        let why = match self.live.holds(name.run()) {
            Ok(false) => return true,
            Ok(true) => Kept::Live,
            Err(_) => Kept::Unknown,
        };
        report.kept.push((name.clone(), why));
        false
    }

    /// Housekeeping: an entry goes once its run is gone and nothing of it is left. Failing to
    /// read or to clear is not an error of the sweep.
    fn tidy_journals(&mut self, unresolved: &BTreeSet<RunId>, report: &mut SweepReport) {
        let Ok(entries) = self.journal.list() else {
            return;
        };
        for (index, (run, _)) in entries.into_iter().enumerate() {
            if index >= MAX_JOURNALS {
                report.journals_ignored = report.journals_ignored.saturating_add(1);
            } else if !unresolved.contains(&run)
                && self.live.holds(run) == Ok(false)
                && self.journal.clear(run).is_ok()
            {
                report.journals_cleared = report.journals_cleared.saturating_add(1);
            }
        }
    }
}

fn fail(report: &mut SweepReport, resource: Resource, why: RunnerError) -> bool {
    report.failed.push(Leftover { resource, why });
    false
}
