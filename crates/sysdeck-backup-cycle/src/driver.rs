//! What a run, a sweep and a question of status have in common: the sockets of the classes, the
//! journal and the locks of the runs.

use std::time::Duration;

use sysdeck_backup_lvm::{FileJournal, FlockLiveness};
use sysdeck_backup_snap::{Config, Journal, Limits, Liveness, SweepError, SweepReport, Sweeper};
use sysdeck_backup_wire::{SocketRunner, UnixConnect};

use crate::Paths;

/// One call to a class has this long, a command of LVM included.
const CLASS_WAIT: Duration = Duration::from_secs(120);

/// A `SnapshotRunner` and an `Inventory` that are the two classes.
pub fn classes(paths: &Paths) -> SocketRunner<UnixConnect> {
    SocketRunner::new(
        UnixConnect::new(&paths.snapshot_socket, &paths.mount_socket),
        CLASS_WAIT,
    )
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
