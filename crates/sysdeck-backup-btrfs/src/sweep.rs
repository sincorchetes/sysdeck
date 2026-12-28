//! What a run that was killed left: a snapshot, its mount, the mount of the top level. The sweep finds
//! it **by what the snapshot says of itself** (our folder, our exact name, a parent that it records)
//! and by the names of the mounts, asks whether its run is alive, and only if it is not gives it
//! back. A subvolume, a snapshot or a mount of anybody else is not read, and never touched.
//!
//! The sweep mounts the top level of each file system itself, at the place of a run that is **its
//! own** (`guard`): the caller holds the lock of that id while it sweeps, so that another sweep sees
//! the mount as alive, and one that is killed leaves a mount that the next sweep takes like any other.

use std::path::PathBuf;

use sysdeck_backup_snap::{FsUuid, Liveness, RunId, RunnerError};

use crate::{SnapRef, runner::BtrfsRunner};

/// Why something of ours was left alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    /// Its run holds its lock: it is going.
    Alive,
    /// It cannot be told whether its run is alive.
    Unknown,
    /// It could not be given back.
    Left(RunnerError),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SweepReport {
    pub removed: u32,
    pub unmounted: u32,
    pub kept: Vec<(RunId, Kept)>,
    /// File systems whose snapshots could not be read.
    pub unread: u32,
}

impl SweepReport {
    /// Nothing is left that the sweep could not deal with, and every file system was read.
    pub fn is_clean(&self) -> bool {
        self.kept.is_empty() && self.unread == 0
    }
}

pub struct Sweeper<'a, R, L> {
    pub runner: &'a mut R,
    pub liveness: &'a mut L,
    /// `/run/sysdeck-backup-mnt`: where runs mount.
    pub run_dir: PathBuf,
    /// The id of this sweep, whose lock the caller holds.
    pub guard: RunId,
}

enum Life {
    Dead,
    Going(Kept),
}

impl<R: BtrfsRunner, L: Liveness> Sweeper<'_, R, L> {
    fn life(&mut self, run: RunId) -> Life {
        match self.liveness.holds(run) {
            Ok(false) => Life::Dead,
            Ok(true) => Life::Going(Kept::Alive),
            Err(_) => Life::Going(Kept::Unknown),
        }
    }

    pub fn sweep(&mut self, filesystems: &[FsUuid]) -> SweepReport {
        let mut report = SweepReport::default();
        let mounts = self.runner.mounted(&self.run_dir).unwrap_or_default();
        let mut dead_tops = Vec::new();
        let guard = self.guard;
        for mount in mounts.into_iter().filter(|m| m.run != guard) {
            match self.life(mount.run) {
                Life::Going(why) => report.kept.push((mount.run, why)),
                Life::Dead if mount.top => dead_tops.push(mount),
                Life::Dead => match self.runner.unmount(&mount.at) {
                    Ok(()) => report.unmounted = report.unmounted.saturating_add(1),
                    Err(RunnerError::Gone) => {}
                    Err(why) => report.kept.push((mount.run, Kept::Left(why))),
                },
            }
        }
        for fs in filesystems {
            self.snapshots_of(fs, &mut report);
        }
        for mount in dead_tops {
            match self.runner.unmount(&mount.at) {
                Ok(()) => report.unmounted = report.unmounted.saturating_add(1),
                Err(RunnerError::Gone) => {}
                Err(why) => report.kept.push((mount.run, Kept::Left(why))),
            }
        }
        report
    }

    fn snapshots_of(&mut self, fs: &FsUuid, report: &mut SweepReport) {
        let top = self.run_dir.join(format!("{}-top", self.guard));
        if self.runner.mount_top(fs, &top).is_err() {
            report.unread = report.unread.saturating_add(1);
            return;
        }
        match self.runner.ours(&top, fs) {
            Err(_) => report.unread = report.unread.saturating_add(1),
            Ok(found) => {
                for snap in found {
                    self.take(&top, &snap, report);
                }
            }
        }
        let _ = self.runner.unmount(&top);
    }

    fn take(&mut self, top: &std::path::Path, snap: &SnapRef, report: &mut SweepReport) {
        let run = snap.name.run();
        if let Life::Going(why) = self.life(run) {
            report.kept.push((run, why));
            return;
        }
        match self.runner.destroy(top, snap) {
            Ok(()) | Err(RunnerError::Gone) => report.removed = report.removed.saturating_add(1),
            Err(why) => report.kept.push((run, Kept::Left(why))),
        }
    }
}
