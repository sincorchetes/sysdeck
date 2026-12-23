//! What a run, a sweep and a question of status have in common: the sockets of the classes, the
//! journal and the locks of the runs.

use std::time::Duration;

use sysdeck_backup_lvm::{FileJournal, FlockLiveness};
use sysdeck_backup_snap::{
    Config, Journal, Limits, Liveness, RunnerError, Source, SweepError, SweepReport, Sweeper,
    ZfsName,
};
use sysdeck_backup_wire::{SocketRunner, SocketZfs, UnixConnect};

use crate::{Need, Paths};

/// One call to a class has this long, a command of LVM included.
const CLASS_WAIT: Duration = Duration::from_secs(120);

/// A `SnapshotRunner` and an `Inventory` that are the two classes.
pub fn classes(paths: &Paths) -> SocketRunner<UnixConnect> {
    SocketRunner::new(
        UnixConnect::new(&paths.snapshot_socket, &paths.mount_socket),
        CLASS_WAIT,
    )
}

/// While guests are frozen the call that makes the snapshot waits no longer than the unit that froze
/// them lets them stay frozen (its watchdog thaws 30 s after the first freeze): past that the answer
/// is of no use, and the cycle does not stand waiting for it.
pub const FROZEN_CREATE_WAIT: Duration = Duration::from_secs(30);

/// How long the call that makes a snapshot may wait when the run has this need of guests: only when
/// guests are frozen is it less than the wait of the other calls.
pub fn create_wait(need: Need) -> Option<Duration> {
    (need == Need::Yes).then_some(FROZEN_CREATE_WAIT)
}

/// The classes, with the wait of the call that makes a snapshot that this run needs.
pub fn classes_for(paths: &Paths, need: Need) -> SocketRunner<UnixConnect> {
    let runner = classes(paths);
    match create_wait(need) {
        Some(wait) => runner.with_create_wait(wait),
        None => runner,
    }
}

pub fn config(paths: &Paths) -> Config {
    Config {
        run_dir: paths.mount_root.clone(),
        limits: Limits::default(),
    }
}

pub fn journal(paths: &Paths) -> FileJournal {
    FileJournal::new(&paths.state_dir, &paths.mount_root)
}

/// What a run killed in the middle left, taken by the live system and not by the journal.
pub fn sweep(paths: &Paths) -> Result<SweepReport, SweepError> {
    let (mut runner, mut journal) = (classes(paths), journal(paths));
    let mut live = FlockLiveness::new(&paths.state_dir);
    Sweeper {
        config: &config(paths),
        runner: &mut runner,
        journal: &mut journal,
        live: &mut live,
    }
    .sweep()
}

/// The report of a sweep in one line: counts only, never a name from the system.
pub fn summary(report: &SweepReport) -> String {
    format!(
        "removed={} unmounted={} kept={} failed={} lookalikes={} journals={}",
        report.removed.len(),
        report.unmounted.len(),
        report.kept.len(),
        report.failed.len(),
        report.lookalikes.len(),
        report.journals_cleared
    )
}

/// The runs that left a journal, and whether each is alive: `run <id> alive|left`. A run that is
/// alive is going; one that is `left` is what the next sweep takes.
pub fn status(paths: &Paths) -> Vec<String> {
    let mut live = FlockLiveness::new(&paths.state_dir);
    let entries = journal(paths).list().unwrap_or_default();
    entries
        .into_iter()
        .map(|(run, _)| match live.holds(run) {
            Ok(true) => format!("run {run} alive"),
            Ok(false) => format!("run {run} left"),
            Err(_) => format!("run {run} unknown"),
        })
        .collect()
}

/// A `ZfsRunner` that is the two classes of ZFS.
pub fn zfs_classes(paths: &Paths) -> SocketZfs<UnixConnect> {
    SocketZfs::new(
        UnixConnect::new(&paths.snapshot_socket, &paths.mount_socket)
            .with_zfs(&paths.zfs_snapshot_socket, &paths.zfs_mount_socket),
        CLASS_WAIT,
    )
}

/// The classes of ZFS, with the wait of the call that makes a snapshot that this run needs.
pub fn zfs_classes_for(paths: &Paths, need: Need) -> SocketZfs<UnixConnect> {
    let runner = zfs_classes(paths);
    match create_wait(need) {
        Some(wait) => runner.with_create_wait(wait),
        None => runner,
    }
}

pub fn zfs_config(paths: &Paths) -> sysdeck_backup_zfs::Config {
    sysdeck_backup_zfs::Config {
        run_dir: paths.mount_root.clone(),
        limits: sysdeck_backup_zfs::Limits::default(),
    }
}

/// What a run on a dataset that was killed left, taken by the live system and by the datasets that
/// root listed. **A machine with no dataset in the list asks nothing of the classes of ZFS**, so one
/// that has no ZFS is not told off for it. The list that cannot be read is an error.
pub fn sweep_zfs(paths: &Paths) -> Result<Option<SweepZfs>, RunnerError> {
    let list = sysdeck_backup_lvm::load_volumes(&paths.volumes)?;
    let datasets: Vec<ZfsName> = list
        .sources()
        .filter_map(|source| match source {
            Source::Zfs(name) => Some(name.clone()),
            Source::Lvm { .. } | Source::Btrfs { .. } => None,
        })
        .collect();
    if datasets.is_empty() {
        return Ok(None);
    }
    let (mut runner, mut live) = (zfs_classes(paths), FlockLiveness::new(&paths.state_dir));
    Ok(Some(
        sysdeck_backup_zfs::Sweeper {
            runner: &mut runner,
            liveness: &mut live,
            run_dir: paths.mount_root.clone(),
        }
        .sweep(&datasets),
    ))
}

pub type SweepZfs = sysdeck_backup_zfs::SweepReport;

/// Counts only, never a name from the system.
pub fn zfs_summary(report: &SweepZfs) -> String {
    format!(
        "zfs removed={} kept={} unread={}",
        report.removed,
        report.kept.len(),
        report.unread
    )
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_run_that_freezes_guests_gives_the_snapshot_less_time_than_the_other_calls() {
        assert_eq!(create_wait(Need::Yes), Some(Duration::from_secs(30)));
        assert_eq!(create_wait(Need::No), None);
        assert_eq!(create_wait(Need::Unknown), None);
        assert!(FROZEN_CREATE_WAIT < CLASS_WAIT);
    }
}
