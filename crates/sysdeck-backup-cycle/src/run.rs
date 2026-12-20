//! One run, from the line that asks for it to the line that says how it ended.

use std::io::Write;
use std::path::Path;

use sysdeck_backup_lvm::{RunLock, load_volumes};
use sysdeck_backup_snap::{
    Capture, Copied, CopyFailure, Cycle, Inventory, LvRef, Report, RunId, RunnerError, State,
};
use sysdeck_backup_wire::{Beginning, CycleRequest, Refusal, end_line};

use crate::{Paths, driver};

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
/// The order is the point. **The lock of the run is taken before anything else**, so that no
/// sweep can take what the run makes while it lives. Then the list of root's: a volume that is
/// not in it is `refused` and nothing else is asked of anyone. Then the pin of the volume, as it
/// is now. Only then does the run begin and the other end hear of it.
pub fn run_cycle(
    paths: &Paths,
    request: &CycleRequest,
    run: RunId,
    now: u64,
    mut reply: impl Write,
    capture: &mut impl Capture,
) -> Option<Report> {
    let mut say = |text: String| {
        let _ = reply.write_all(text.as_bytes());
        let _ = reply.flush();
    };
    let allowed = load_volumes(&paths.volumes).map(|list| list.contains(&request.vg, &request.lv));
    match allowed {
        Ok(true) => {}
        Ok(false) => return refuse(&mut say, Refusal::Refused),
        Err(_) => return refuse(&mut say, Refusal::Failed),
    }
    let lock = match RunLock::take(&paths.state_dir, run) {
        Ok(lock) => lock,
        Err(RunnerError::Busy) => return refuse(&mut say, Refusal::Busy),
        Err(_) => return refuse(&mut say, Refusal::Failed),
    };
    let mut runner = driver::classes(paths);
    let pin = match runner.find(&request.vg, &request.lv) {
        Ok(Some(seen)) => LvRef {
            vg: request.vg.clone(),
            lv: request.lv.clone(),
            uuid: seen.uuid,
        },
        Ok(None) => return refuse_with(lock, &mut say, Refusal::Refused),
        Err(_) => return refuse_with(lock, &mut say, Refusal::Failed),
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
    lock.release();
    crate::history::remember(paths, request, now, &report);
    say(end_line(report.end, &report.copied));
    Some(report)
}

fn refuse(say: &mut impl FnMut(String), why: Refusal) -> Option<Report> {
    say(Beginning::Not(why).encode());
    None
}

fn refuse_with(lock: RunLock, say: &mut impl FnMut(String), why: Refusal) -> Option<Report> {
    lock.release();
    refuse(say, why)
}

/// A run that ended well is `Done` and nothing else is.
pub fn succeeded(report: &Option<Report>) -> bool {
    report.as_ref().is_some_and(|r| r.end == State::Done)
}
