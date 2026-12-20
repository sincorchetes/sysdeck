//! One run, from the line that asks for it to the line that says how it ended.

use std::io::Write;
use std::path::Path;

use sysdeck_backup_lvm::{RunLock, load_volumes};
use sysdeck_backup_snap::{
    Capture, Copied, CopyFailure, Cycle, Inventory, LvRef, LvmName, RunId, RunnerError, Source,
    State,
};
use sysdeck_backup_wire::{Beginning, CycleRequest, Refusal, end_line};

use crate::{Paths, Ran, driver, zfs_run};

/// The copy of a trial: nothing is copied. It asks once whether to go on, so that the space of
/// the snapshot is read, and says it is done.
pub struct Trial;

impl Capture for Trial {
    fn copy(
        &mut self,
        _from: &Path,
        go_on: &mut dyn FnMut() -> bool,
    ) -> Result<Copied, CopyFailure> {
        if go_on() {
            Ok(Copied::Nothing)
        } else {
            Err(CopyFailure::Stopped)
        }
    }
}

/// Says how the run began and, if it did, how it ended. The writing is on a connection that the
/// other end may have closed: a failure to write is nobody's problem, the run goes on.
///
/// The order is the point. The list of root's first: a source that is not in it is `refused` and
/// nothing else is asked of anyone. Then **the lock of the run, before anything is made**, so that
/// no sweep can take what the run makes while it lives. Then the pin of the source, as it is now.
/// Only then does the run begin and the other end hear of it. The layer is the one the source
/// says: a volume goes through the two classes of LVM, a dataset through the two of ZFS.
pub fn run_cycle(
    paths: &Paths,
    request: &CycleRequest,
    run: RunId,
    now: u64,
    mut reply: impl Write,
    capture: &mut impl Capture,
) -> Option<Ran> {
    let mut say = |text: String| {
        let _ = reply.write_all(text.as_bytes());
        let _ = reply.flush();
    };
    match load_volumes(&paths.volumes).map(|list| list.contains_source(&request.source)) {
        Ok(true) => {}
        Ok(false) => return refuse(&mut say, Refusal::Refused),
        Err(_) => return refuse(&mut say, Refusal::Failed),
    }
    let lock = match RunLock::take(&paths.state_dir, run) {
        Ok(lock) => lock,
        Err(RunnerError::Busy) => return refuse(&mut say, Refusal::Busy),
        Err(_) => return refuse(&mut say, Refusal::Failed),
    };
    let ran = match &request.source {
        Source::Lvm { vg, lv } => run_lvm(paths, (vg, lv), run, now, &mut say, capture),
        Source::Zfs(dataset) => zfs_run::run_zfs(paths, dataset, run, now, &mut say, capture),
        // The layer of Btrfs is not on: the lists that the services read refuse such a source, so this
        // is a request that was never on the list, and it is refused all the same.
        Source::Btrfs { .. } => Err(Refusal::Refused),
    };
    lock.release();
    match ran {
        Ok(ran) => {
            crate::history::remember(paths, &request.source, now, &ran);
            say(end_line(ran.end, &ran.copied));
            Some(ran)
        }
        Err(why) => refuse(&mut say, why),
    }
}

/// The run on a logical volume, once the lock is held. `Err` is a run that did not begin.
fn run_lvm(
    paths: &Paths,
    (vg, lv): (&LvmName, &LvmName),
    run: RunId,
    now: u64,
    say: &mut impl FnMut(String),
    capture: &mut impl Capture,
) -> Result<Ran, Refusal> {
    let mut runner = driver::classes(paths);
    let pin = match runner.find(vg, lv) {
        Ok(Some(seen)) => LvRef {
            vg: vg.clone(),
            lv: lv.clone(),
            uuid: seen.uuid,
        },
        Ok(None) => return Err(Refusal::Refused),
        Err(_) => return Err(Refusal::Failed),
    };
    say(Beginning::Began(run).encode());
    let (config, mut journal) = (driver::config(paths), driver::journal(paths));
    let report = Cycle {
        config: &config,
        runner: &mut runner,
        journal: &mut journal,
        capture,
    }
    .run(&sysdeck_backup_snap::Request { pin, run, now });
    Ok(Ran::of_lvm(&report))
}

fn refuse(say: &mut impl FnMut(String), why: Refusal) -> Option<Ran> {
    say(Beginning::Not(why).encode());
    None
}

/// A run that ended well is `Done` and nothing else is.
pub fn succeeded(ran: &Option<Ran>) -> bool {
    ran.as_ref().is_some_and(|r| r.end == State::Done)
}
