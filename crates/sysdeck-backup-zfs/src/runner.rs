//! What a run and the sweep ask of ZFS, one method for each step, and the runner that does it with
//! the commands of `argv` over a command layer. It acts only on **a snapshot of ours that it has just
//! read again**: the name has our exact shape, the marker is the run in the name, and the guid is the
//! one that was seen.

use std::path::Path;

use sysdeck_backup_snap::{RunnerError, SnapshotName, ZfsName};

use crate::{
    argv::{Call, HOLD_TAG},
    exec::{Exec, ExecError, Output},
    parse::{self, Inspection},
    snapshot::{SnapRef, Snapshot},
};

pub trait ZfsRunner {
    /// A live read of the dataset.
    fn inspect(&mut self, dataset: &ZfsName) -> Result<Inspection, RunnerError>;
    /// One snapshot of that dataset, marked, and what is read of it afterwards.
    fn create(&mut self, dataset: &ZfsName, name: &SnapshotName) -> Result<SnapRef, RunnerError>;
    /// A hold, so that nobody destroys it while it is read.
    fn hold(&mut self, snap: &SnapRef) -> Result<(), RunnerError>;
    /// Read-only, where `at` is.
    fn mount(&mut self, snap: &SnapRef, at: &Path) -> Result<(), RunnerError>;
    fn unmount(&mut self, at: &Path) -> Result<(), RunnerError>;
    /// `Gone` when there is no hold of ours.
    fn release(&mut self, snap: &SnapRef) -> Result<(), RunnerError>;
    /// Only a snapshot that carries our name, our marker and this guid. `Busy` while it is held or
    /// mounted, `Gone` when it is not there.
    fn destroy(&mut self, snap: &SnapRef) -> Result<(), RunnerError>;
    /// The snapshots of ours that the dataset has.
    fn ours(&mut self, dataset: &ZfsName) -> Result<Vec<SnapRef>, RunnerError>;
}

pub struct CommandRunner<E> {
    exec: E,
}

impl<E: Exec> CommandRunner<E> {
    pub fn new(exec: E) -> Self {
        Self { exec }
    }

    pub fn into_exec(self) -> E {
        self.exec
    }

    fn run(&mut self, call: &Call) -> Result<Output, RunnerError> {
        self.exec.run(call).map_err(|error| match error {
            ExecError::TimedOut => RunnerError::TimedOut,
            ExecError::Spawn | ExecError::TooMuch => RunnerError::Failed,
        })
    }

    /// The output of a command that has to end well.
    fn must(&mut self, call: &Call) -> Result<String, RunnerError> {
        let output = self.run(call)?;
        if output.success {
            Ok(output.stdout)
        } else {
            Err(RunnerError::Failed)
        }
    }

    fn listing(&mut self, dataset: &ZfsName) -> Result<Vec<SnapRef>, RunnerError> {
        let text = self.must(&Call::ours(dataset))?;
        parse::listing(&text)
            .map(|listing| listing.ours)
            .map_err(|_| RunnerError::Failed)
    }

    /// The snapshot as it is now, before it is mounted or destroyed: `Gone` if it is not there,
    /// `Failed` if somebody made another with the same name (another guid).
    fn confirm(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        let live = self.listing(snap.snapshot.dataset())?;
        match live.iter().find(|found| found.snapshot == snap.snapshot) {
            None => Err(RunnerError::Gone),
            Some(found) if found.guid != snap.guid => Err(RunnerError::Failed),
            Some(_) => Ok(()),
        }
    }

    /// Whether our hold is on the snapshot; `None` when the command cannot say (it is not there).
    fn held(&mut self, snapshot: &Snapshot) -> Option<bool> {
        let output = self
            .run(&Call::holds(snapshot))
            .ok()
            .filter(|o| o.success)?;
        let tags = parse::holds(&output.stdout).ok()?;
        Some(tags.iter().any(|tag| tag == HOLD_TAG))
    }
}

impl<E: Exec> ZfsRunner for CommandRunner<E> {
    fn inspect(&mut self, dataset: &ZfsName) -> Result<Inspection, RunnerError> {
        let text = self.must(&Call::inspect(dataset))?;
        parse::inspection(&text).map_err(|_| RunnerError::Failed)
    }

    fn create(&mut self, dataset: &ZfsName, name: &SnapshotName) -> Result<SnapRef, RunnerError> {
        let snapshot = Snapshot::new(dataset.clone(), name.clone());
        self.must(&Call::create(&snapshot, name.run()))?;
        self.listing(dataset)?
            .into_iter()
            .find(|found| found.snapshot == snapshot)
            .ok_or(RunnerError::Failed)
    }

    fn hold(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        self.must(&Call::hold(&snap.snapshot)).map(drop)
    }

    fn mount(&mut self, snap: &SnapRef, at: &Path) -> Result<(), RunnerError> {
        let call = Call::mount(&snap.snapshot, at).map_err(|_| RunnerError::Failed)?;
        self.confirm(snap)?;
        self.must(&call).map(drop)
    }

    fn unmount(&mut self, at: &Path) -> Result<(), RunnerError> {
        let call = Call::unmount(at).map_err(|_| RunnerError::Failed)?;
        self.must(&call).map(drop)
    }

    fn release(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        if self.run(&Call::release(&snap.snapshot))?.success {
            return Ok(());
        }
        match self.held(&snap.snapshot) {
            Some(true) => Err(RunnerError::Failed),
            Some(false) | None => Err(RunnerError::Gone),
        }
    }

    fn destroy(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        self.confirm(snap)?;
        if self.run(&Call::destroy(&snap.snapshot))?.success {
            return Ok(());
        }
        match self.held(&snap.snapshot) {
            Some(true) => Err(RunnerError::Busy),
            _ => Err(RunnerError::Failed),
        }
    }

    fn ours(&mut self, dataset: &ZfsName) -> Result<Vec<SnapRef>, RunnerError> {
        self.listing(dataset)
    }
}
