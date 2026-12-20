//! A Btrfs in memory for the tests of the run and of the sweep: file systems with subvolumes, snapshots
//! that are made and removed, mounts, steps that fail, and somebody who changes things in the middle of
//! a run.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use sysdeck_backup_snap::{FsUuid, RunnerError, SubvolumePath};

use crate::{SnapRef, SubvolUuid, runner::Inspection};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Mount {
    Top(FsUuid),
    Snapshot(SnapRef),
}

#[derive(Default)]
pub struct FakeBtrfs {
    pub(crate) filesystems: HashSet<FsUuid>,
    pub(crate) subvolumes: HashMap<(FsUuid, SubvolumePath), Inspection>,
    pub(crate) snapshots: Vec<SnapRef>,
    /// Snapshots of anybody else, by their text, which are never ours.
    foreign: HashSet<String>,
    pub(crate) mounts: BTreeMap<PathBuf, Mount>,
    failures: HashMap<&'static str, RunnerError>,
    /// `(step, nth time, file system, subvolume, what happens)`.
    changes: Vec<(&'static str, usize, FsUuid, SubvolumePath, Change)>,
    counts: HashMap<&'static str, usize>,
    vanishes: Vec<(&'static str, usize)>,
    pub(crate) next: u64,
    /// Every step, as `step what`, in order.
    pub log: Vec<String>,
}

/// What somebody does to a subvolume in the middle of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// It is made again: another UUID and the same path.
    Replaced,
    /// A subvolume comes to be inside it.
    Nested,
    /// Another Btrfs is mounted inside it.
    MountedInside,
}

impl FakeBtrfs {
    pub fn new() -> Self {
        Self {
            next: 1000,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn with_subvolume(
        mut self,
        fs: &FsUuid,
        subvolume: &SubvolumePath,
        inspection: Inspection,
    ) -> Self {
        self.filesystems.insert(fs.clone());
        self.subvolumes
            .insert((fs.clone(), subvolume.clone()), inspection);
        self
    }

    /// The step (`mount_top`, `inspect`, `create`, `mount_snapshot`, `unmount`, `destroy`, `ours`,
    /// `mounted`) fails.
    pub fn fail(&mut self, step: &'static str, why: RunnerError) {
        self.failures.insert(step, why);
    }

    pub fn heal(&mut self, step: &'static str) {
        self.failures.remove(step);
    }

    /// `change` is made to the subvolume when `step` is made for the `nth` time.
    pub fn change_at(
        &mut self,
        step: &'static str,
        nth: usize,
        fs: &FsUuid,
        subvolume: &SubvolumePath,
        change: Change,
    ) {
        self.changes
            .push((step, nth, fs.clone(), subvolume.clone(), change));
    }

    /// Every snapshot is removed (by somebody) when `step` is made for the `nth` time.
    pub fn vanish_at(&mut self, step: &'static str, nth: usize) {
        self.vanishes.push((step, nth));
    }

    /// A snapshot as a killed run leaves it, with the mounts that it had.
    pub fn plant(&mut self, snap: &SnapRef, mounted_at: Option<&Path>, top_at: Option<&Path>) {
        self.filesystems.insert(snap.fs.clone());
        self.snapshots.push(snap.clone());
        if let Some(at) = mounted_at {
            self.mounts
                .insert(at.to_owned(), Mount::Snapshot(snap.clone()));
        }
        if let Some(at) = top_at {
            self.mounts
                .insert(at.to_owned(), Mount::Top(snap.fs.clone()));
        }
    }

    /// A mount of the top level of a file system, as a killed run leaves it.
    pub fn plant_top(&mut self, fs: &FsUuid, at: &Path) {
        self.filesystems.insert(fs.clone());
        self.mounts.insert(at.to_owned(), Mount::Top(fs.clone()));
    }

    /// A snapshot of somebody else (not in our shape, or without a parent).
    pub fn plant_foreign(&mut self, text: &str) {
        self.foreign.insert(text.to_owned());
    }

    pub fn snapshots(&self) -> &[SnapRef] {
        &self.snapshots
    }

    /// The places where something of ours is mounted.
    pub fn mounts(&self) -> Vec<&PathBuf> {
        self.mounts.keys().collect()
    }

    pub fn foreign(&self) -> &HashSet<String> {
        &self.foreign
    }

    pub fn subvolume(&self, fs: &FsUuid, subvolume: &SubvolumePath) -> Option<&Inspection> {
        self.subvolumes.get(&(fs.clone(), subvolume.clone()))
    }

    pub(crate) fn uuid(&mut self) -> SubvolUuid {
        self.next += 1;
        SubvolUuid::numbered(self.next)
    }

    pub(crate) fn step(&mut self, step: &'static str, what: &str) -> Result<(), RunnerError> {
        self.log.push(format!("{step} {what}"));
        let nth = {
            let count = self.counts.entry(step).or_insert(0);
            *count += 1;
            *count
        };
        let due: Vec<(FsUuid, SubvolumePath, Change)> = self
            .changes
            .iter()
            .filter(|(s, n, ..)| *s == step && *n == nth)
            .map(|(_, _, fs, path, change)| (fs.clone(), path.clone(), *change))
            .collect();
        for (fs, path, change) in due {
            let fresh = self.uuid();
            if let Some(found) = self.subvolumes.get_mut(&(fs, path)) {
                match change {
                    Change::Replaced => found.uuid = fresh,
                    Change::Nested => found.nested += 1,
                    Change::MountedInside => found.mounted_inside += 1,
                }
            }
        }
        if self.vanishes.contains(&(step, nth)) {
            self.snapshots.clear();
        }
        self.failures.get(step).map_or(Ok(()), |why| Err(*why))
    }

    pub(crate) fn top_of(&self, top: &Path) -> Result<&FsUuid, RunnerError> {
        match self.mounts.get(top) {
            Some(Mount::Top(fs)) => Ok(fs),
            _ => Err(RunnerError::Failed),
        }
    }
}
