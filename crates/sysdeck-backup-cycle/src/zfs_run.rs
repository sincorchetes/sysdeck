//! The run on a ZFS dataset, once the lock is held: read the dataset to pin its guid, say that the run
//! began, and go through the two classes of ZFS. What it reads, makes and gives back is the model of
//! `sysdeck-backup-zfs`; here there is only the order.
//!
//! If the profile of guests has a machine in it, the snapshot is made with them frozen (`Quiesced`),
//! as it is for a logical volume; a profile that cannot be read is a run that does not begin.

use sysdeck_backup_snap::{Capture, RunId, Source, ZfsName};
use sysdeck_backup_wire::{Beginning, Refusal};
use sysdeck_backup_zfs::{Cycle, Report, Request, ZfsRunner};

use crate::{Need, Paths, Quiesced, Ran, SocketFreezer, driver, quiesce};

pub fn run_zfs(
    paths: &Paths,
    dataset: &ZfsName,
    run: RunId,
    now: u64,
    say: &mut impl FnMut(String),
    capture: &mut impl Capture,
) -> Result<Ran, Refusal> {
    let need = quiesce::need(&paths.guests);
    if need == Need::Unknown {
        return Err(Refusal::Failed);
    }
    let mut runner = driver::zfs_classes_for(paths, need);
    // The guid of the dataset as it is now: the run acts on this one and on no other that is made
    // with the same name later.
    let pin = runner.inspect(dataset).map_err(|_| Refusal::Failed)?.guid;
    say(Beginning::Began(run).encode());
    let request = Request {
        dataset: dataset.clone(),
        pin,
        run,
        now,
    };
    let report = if need == Need::Yes {
        let freezer = SocketFreezer::new(&paths.guest_socket);
        let source = Source::Zfs(dataset.clone());
        let mut quiesced = Quiesced::new(runner, freezer, run, source);
        drive(paths, &mut quiesced, &request, capture)
    } else {
        drive(paths, &mut runner, &request, capture)
    };
    Ok(Ran::of_zfs(&report))
}

/// One run of the layer on `runner`.
fn drive<R: ZfsRunner>(
    paths: &Paths,
    runner: &mut R,
    request: &Request,
    capture: &mut impl Capture,
) -> Report {
    let config = driver::zfs_config(paths);
    Cycle {
        config: &config,
        runner,
        capture,
    }
    .run(request)
}
