//! One run on a dataset: check and pin, snapshot (marked), hold, mount read-only, copy, check again,
//! and then the cleanup, which is **unconditional**: whatever failed, each step that was reached is
//! given back, and what cannot be is reported and left for the sweep, never hidden.

use std::path::PathBuf;

use sysdeck_backup_snap::{Capture, Copied, RunId, RunnerError, SnapshotName, ZfsName};

use crate::{
    parse::{CanMount, Inspection},
    report::{Cause, Leftover, Refusal, Report, Resource},
    runner::ZfsRunner,
    snapshot::SnapRef,
};

/// 256 MiB (268,435,456 bytes): a pool with less is not given a snapshot.
const MIN_AVAILABLE: u64 = 268_435_456;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The least that the dataset may have left to write.
    pub min_available: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            min_available: MIN_AVAILABLE,
        }
    }
}

pub struct Config {
    /// `/run/sysdeck-backup`: each run mounts in `<run_dir>/<run id>`.
    pub run_dir: PathBuf,
    pub limits: Limits,
}

pub struct Request {
    pub dataset: ZfsName,
    /// The guid that the dataset had when the profile was applied.
    pub pin: u64,
    pub run: RunId,
    /// Unix seconds, given by the caller so that a test owns the clock.
    pub now: u64,
}

/// What the run holds right now, in the order it will give it back.
#[derive(Default)]
struct Held {
    snap: Option<SnapRef>,
    hold: bool,
    mount: Option<PathBuf>,
}

pub struct Cycle<'a, R, C> {
    pub config: &'a Config,
    pub runner: &'a mut R,
    pub capture: &'a mut C,
}

impl<R: ZfsRunner, C: Capture> Cycle<'_, R, C> {
    pub fn run(&mut self, request: &Request) -> Report {
        let mut held = Held::default();
        let outcome = self.forward(request, &mut held);
        let left = self.cleanup(&held);
        Report { outcome, left }
    }

    fn forward(&mut self, req: &Request, held: &mut Held) -> Result<Copied, Cause> {
        let found = self.inspect(req)?;
        self.admit(&found)?;
        let name = SnapshotName::new(req.now, req.run).map_err(|_| Cause::Internal)?;
        self.inspect(req)?;
        let snap = self
            .runner
            .create(&req.dataset, &name)
            .map_err(|_| Cause::Create)?;
        held.snap = Some(snap.clone());
        self.runner.hold(&snap).map_err(|_| Cause::Hold)?;
        held.hold = true;
        self.inspect(req)?;
        let at = self.config.run_dir.join(req.run.to_string());
        self.runner.mount(&snap, &at).map_err(|_| Cause::Mount)?;
        held.mount = Some(at.clone());
        let copied = self.capture.copy(&at, &mut || true).map_err(Cause::Copy)?;
        self.still_there(&snap)?;
        Ok(copied)
    }

    /// A live read of the dataset, and that it is the one that was pinned.
    fn inspect(&mut self, req: &Request) -> Result<Inspection, Cause> {
        let found = self
            .runner
            .inspect(&req.dataset)
            .map_err(|_| Cause::Inspect)?;
        if found.guid == req.pin {
            Ok(found)
        } else {
            Err(Cause::Changed)
        }
    }

    fn admit(&self, found: &Inspection) -> Result<(), Cause> {
        let refusal = if !found.filesystem {
            Refusal::NotAFilesystem
        } else if found.canmount == CanMount::Off {
            Refusal::NotMountable
        } else if found.encrypted && !found.key_loaded {
            Refusal::KeyUnavailable
        } else if found.available < self.config.limits.min_available {
            Refusal::NoSpace
        } else {
            return Ok(());
        };
        Err(Cause::Refused(refusal))
    }

    /// Our snapshot is still what it was: there, with its guid.
    fn still_there(&mut self, snap: &SnapRef) -> Result<(), Cause> {
        let live = self
            .runner
            .ours(snap.snapshot.dataset())
            .map_err(|_| Cause::Changed)?;
        if live.contains(snap) {
            Ok(())
        } else {
            Err(Cause::Changed)
        }
    }

    /// Each step that was reached is given back, in the order that works, whatever happened before.
    fn cleanup(&mut self, held: &Held) -> Vec<Leftover> {
        let mut left = Vec::new();
        let mut note = |resource, result: Result<(), RunnerError>| match result {
            Ok(()) | Err(RunnerError::Gone) => {}
            Err(why) => left.push(Leftover { resource, why }),
        };
        if let Some(at) = &held.mount {
            note(Resource::Mount, self.runner.unmount(at));
        }
        if let (true, Some(snap)) = (held.hold, &held.snap) {
            note(Resource::Hold, self.runner.release(snap));
        }
        if let Some(snap) = &held.snap {
            note(Resource::Snapshot, self.runner.destroy(snap));
        }
        left
    }
}
