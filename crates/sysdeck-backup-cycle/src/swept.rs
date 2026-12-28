//! The sweep that somebody asks for on the socket of the runs: the three layers, and one line of
//! counts for whoever asked. The front service on the bus cannot reach a class, so it asks here.

use crate::{Paths, btrfs_summary, fresh_run, summary, sweep, sweep_btrfs, sweep_zfs, zfs_summary};

/// What the sweeps of the volumes, of the datasets and of the subvolumes did, in one line of counts
/// and no name from the system. A machine with no dataset or no subvolume in the list says nothing
/// of them. `None` when one of the sweeps could not be made.
pub fn swept(paths: &Paths) -> Option<String> {
    let mut said = summary(&sweep(paths).ok()?);
    if let Some(report) = sweep_zfs(paths).ok()? {
        said = format!("{said} {}", zfs_summary(&report));
    }
    if let Some(report) = sweep_btrfs(paths, fresh_run).ok()? {
        said = format!("{said} {}", btrfs_summary(&report));
    }
    Some(said)
}
