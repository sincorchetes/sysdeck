//! What a run that was killed left: a snapshot, its hold, its mount. The sweep finds it **by what the
//! snapshot says of itself** (our exact name and our marker, in the datasets that root listed), asks
//! whether its run is alive, and only if it is not gives it back. A snapshot, a hold or a mount of
//! anybody else is not read, and never touched.

use std::path::PathBuf;

use sysdeck_backup_snap::{Liveness, RunnerError, ZfsName};

use crate::{runner::ZfsRunner, snapshot::Snapshot};

/// Why a snapshot of ours was left alone.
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
    pub kept: Vec<(Snapshot, Kept)>,
    /// Datasets whose snapshots could not be read.
    pub unread: u32,
}

pub struct Sweeper<'a, R, L> {
    pub runner: &'a mut R,
    pub liveness: &'a mut L,
    /// `/run/sysdeck-backup`: where a run mounts.
    pub run_dir: PathBuf,
}

impl<R: ZfsRunner, L: Liveness> Sweeper<'_, R, L> {
    pub fn sweep(&mut self, datasets: &[ZfsName]) -> SweepReport {
        let mut report = SweepReport::default();
        for dataset in datasets {
            let Ok(found) = self.runner.ours(dataset) else {
                report.unread = report.unread.saturating_add(1);
                continue;
            };
            for snap in found {
                let run = snap.snapshot.run();
                match self.liveness.holds(run) {
                    Ok(false) => {}
                    Ok(true) => {
                        report.kept.push((snap.snapshot, Kept::Alive));
                        continue;
                    }
                    Err(_) => {
                        report.kept.push((snap.snapshot, Kept::Unknown));
                        continue;
                    }
                }
                // Whether it is mounted or held is not asked: what is not there is `Gone`, and a
                // snapshot that is still in use cannot be destroyed.
                let _ = self.runner.unmount(&self.run_dir.join(run.to_string()));
                let _ = self.runner.release(&snap);
                match self.runner.destroy(&snap) {
                    Ok(()) | Err(RunnerError::Gone) => {
                        report.removed = report.removed.saturating_add(1)
                    }
                    Err(why) => report.kept.push((snap.snapshot, Kept::Left(why))),
                }
            }
        }
        report
    }
}

impl SweepReport {
    /// Nothing is left that the sweep could not deal with, and every dataset was read.
    pub fn is_clean(&self) -> bool {
        self.kept.is_empty() && self.unread == 0
    }
}
