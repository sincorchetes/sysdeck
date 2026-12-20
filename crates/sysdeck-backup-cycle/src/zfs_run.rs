//! The run on a ZFS dataset, once the lock is held: read the dataset to pin its guid, say that the run
//! began, and go through the two classes of ZFS. What it reads, makes and gives back is the model of
//! `sysdeck-backup-zfs`; here there is only the order.

use sysdeck_backup_snap::{Capture, RunId, ZfsName};
use sysdeck_backup_wire::{Beginning, Refusal};
use sysdeck_backup_zfs::{Cycle, Request, ZfsRunner};

use crate::{Paths, Ran, driver};

pub fn run_zfs(
    paths: &Paths,
    dataset: &ZfsName,
    run: RunId,
    now: u64,
    say: &mut impl FnMut(String),
    capture: &mut impl Capture,
) -> Result<Ran, Refusal> {
    let mut runner = driver::zfs_classes(paths);
    // The guid of the dataset as it is now: the run acts on this one and on no other that is made
    // with the same name later.
    let pin = runner.inspect(dataset).map_err(|_| Refusal::Failed)?.guid;
    say(Beginning::Began(run).encode());
    let config = driver::zfs_config(paths);
    let report = Cycle {
        config: &config,
        runner: &mut runner,
        capture,
    }
    .run(&Request {
        dataset: dataset.clone(),
        pin,
        run,
        now,
    });
    Ok(Ran::of_zfs(&report))
}
