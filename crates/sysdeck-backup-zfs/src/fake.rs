//! A ZFS that is in memory: it does what the real one is expected to do, closely enough for the run
//! and the sweep to be tested against it, and it **writes down every snapshot, hold and mount of
//! anybody else that it was asked to touch**, which must stay empty.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use sysdeck_backup_snap::{RunnerError, SnapshotName, ZfsName};

use crate::{
    parse::Inspection,
    runner::ZfsRunner,
    snapshot::{SnapRef, Snapshot},
};

#[derive(Default)]
pub struct FakeZfs {
    datasets: HashMap<ZfsName, Inspection>,
    snapshots: Vec<SnapRef>,
    /// Snapshots that somebody else made, by their text, which are never ours.
    foreign: HashSet<String>,
    held: HashSet<Snapshot>,
    mounted: HashMap<PathBuf, Snapshot>,
    failures: HashMap<&'static str, RunnerError>,
    /// `(step, nth time, dataset, guid)`: when the step is made that time, the dataset becomes that.
    swaps: Vec<(&'static str, usize, ZfsName, u64)>,
    counts: HashMap<&'static str, usize>,
    /// `(step, nth time)`: when the step is made that time, every snapshot is gone (somebody destroyed them).
    vanishes: Vec<(&'static str, usize)>,
    next_guid: u64,
    /// Every step, as `step text`, in order.
    pub log: Vec<String>,
}

impl FakeZfs {
    pub fn new() -> Self {
        Self {
            next_guid: 1000,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn with_dataset(mut self, dataset: &ZfsName, inspection: Inspection) -> Self {
        self.datasets.insert(dataset.clone(), inspection);
        self
    }

    /// The step (`inspect`, `create`, `hold`, `mount`, `unmount`, `release`, `destroy`, `ours`) fails.
    pub fn fail(&mut self, step: &'static str, why: RunnerError) {
        self.failures.insert(step, why);
    }

    pub fn heal(&mut self, step: &'static str) {
        self.failures.remove(step);
    }

    /// The dataset is destroyed and made again: another guid, and the same name.
    pub fn replace(&mut self, dataset: &ZfsName, guid: u64) {
        if let Some(found) = self.datasets.get_mut(dataset) {
            found.guid = guid;
        }
    }

    /// The dataset is destroyed and made again (another guid) when `step` is made for the `nth` time:
    /// somebody changes it in the middle of a run.
    pub fn swap_at(&mut self, step: &'static str, nth: usize, dataset: &ZfsName, guid: u64) {
        self.swaps.push((step, nth, dataset.clone(), guid));
    }

    /// Every snapshot is destroyed (by somebody) when `step` is made for the `nth` time.
    pub fn vanish_at(&mut self, step: &'static str, nth: usize) {
        self.vanishes.push((step, nth));
    }

    /// A snapshot as a killed run leaves it, with the hold and the mount that it had.
    pub fn plant(&mut self, snap: &SnapRef, held: bool, mounted_at: Option<&Path>) {
        self.snapshots.push(snap.clone());
        if held {
            self.held.insert(snap.snapshot.clone());
        }
        if let Some(at) = mounted_at {
            self.mounted.insert(at.to_owned(), snap.snapshot.clone());
        }
    }

    /// A snapshot of somebody else (not in our shape, or without our marker).
    pub fn plant_foreign(&mut self, text: &str) {
        self.foreign.insert(text.to_owned());
    }

    pub fn snapshots(&self) -> &[SnapRef] {
        &self.snapshots
    }

    pub fn is_held(&self, snapshot: &Snapshot) -> bool {
        self.held.contains(snapshot)
    }

    pub fn mounts(&self) -> Vec<&PathBuf> {
        self.mounted.keys().collect()
    }

    /// The snapshots of anybody else that are still there.
    pub fn foreign(&self) -> &HashSet<String> {
        &self.foreign
    }

    fn step(&mut self, step: &'static str, what: &str) -> Result<(), RunnerError> {
        self.log.push(format!("{step} {what}"));
        let nth = {
            let count = self.counts.entry(step).or_insert(0);
            *count += 1;
            *count
        };
        let due: Vec<(ZfsName, u64)> = self
            .swaps
            .iter()
            .filter(|(s, n, _, _)| *s == step && *n == nth)
            .map(|(_, _, dataset, guid)| (dataset.clone(), *guid))
            .collect();
        for (dataset, guid) in due {
            self.replace(&dataset, guid);
        }
        if self.vanishes.contains(&(step, nth)) {
            self.snapshots.clear();
            self.held.clear();
        }
        self.failures.get(step).map_or(Ok(()), |why| Err(*why))
    }
}

impl ZfsRunner for FakeZfs {
    fn inspect(&mut self, dataset: &ZfsName) -> Result<Inspection, RunnerError> {
        self.step("inspect", dataset.as_str())?;
        self.datasets
            .get(dataset)
            .copied()
            .ok_or(RunnerError::Failed)
    }

    fn create(&mut self, dataset: &ZfsName, name: &SnapshotName) -> Result<SnapRef, RunnerError> {
        self.step("create", &format!("{dataset}@{name}"))?;
        if !self.datasets.contains_key(dataset) {
            return Err(RunnerError::Failed);
        }
        self.next_guid += 1;
        let made = SnapRef {
            snapshot: Snapshot::new(dataset.clone(), name.clone()),
            guid: self.next_guid,
        };
        self.snapshots.push(made.clone());
        Ok(made)
    }

    fn hold(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        self.step("hold", &snap.snapshot.to_string())?;
        if !self.snapshots.contains(snap) {
            return Err(RunnerError::Failed);
        }
        self.held.insert(snap.snapshot.clone());
        Ok(())
    }

    fn mount(&mut self, snap: &SnapRef, at: &Path) -> Result<(), RunnerError> {
        self.step("mount", &format!("{} {}", snap.snapshot, at.display()))?;
        if !self.snapshots.contains(snap) {
            return Err(RunnerError::Failed);
        }
        self.mounted.insert(at.to_owned(), snap.snapshot.clone());
        Ok(())
    }

    fn unmount(&mut self, at: &Path) -> Result<(), RunnerError> {
        self.step("unmount", &at.display().to_string())?;
        self.mounted.remove(at).map(drop).ok_or(RunnerError::Gone)
    }

    fn release(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        self.step("release", &snap.snapshot.to_string())?;
        if self.held.remove(&snap.snapshot) {
            Ok(())
        } else {
            Err(RunnerError::Gone)
        }
    }

    fn destroy(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        self.step("destroy", &snap.snapshot.to_string())?;
        let at = self
            .snapshots
            .iter()
            .position(|s| s.snapshot == snap.snapshot)
            .ok_or(RunnerError::Gone)?;
        if self.snapshots[at].guid != snap.guid {
            return Err(RunnerError::Failed);
        }
        let mounted = self.mounted.values().any(|s| *s == snap.snapshot);
        if self.held.contains(&snap.snapshot) || mounted {
            return Err(RunnerError::Busy);
        }
        self.snapshots.remove(at);
        Ok(())
    }

    fn ours(&mut self, dataset: &ZfsName) -> Result<Vec<SnapRef>, RunnerError> {
        self.step("ours", dataset.as_str())?;
        Ok(self
            .snapshots
            .iter()
            .filter(|s| s.snapshot.dataset() == dataset)
            .cloned()
            .collect())
    }
}
