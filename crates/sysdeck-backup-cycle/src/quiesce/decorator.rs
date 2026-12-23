//! The call that makes a snapshot, with the guests frozen around it.
//!
//! `Quiesced` is a `SnapshotRunner` that is the one it wraps in everything but `create`. **It never
//! removes anything itself**: a snapshot that must not be believed (the unit thawed before the cycle
//! asked, or said nothing) is handed back as made, and every later step that would use it (`activate`
//! and `mount`) fails, so that **the cleanup of the run, which is unconditional and has the journal**,
//! takes it away and reports what it cannot. A removal here could block for as long as LVM is stuck
//! and would have a say in what error the run ends with.

use std::path::Path;

use sysdeck_backup_snap::{
    Inspection, LvRef, Plan, RunId, RunnerError, SnapRef, SnapshotRunner, Source, Usage,
};

use super::{Freezer, Froze, Thawed};

pub struct Quiesced<R, F> {
    inner: R,
    freezer: F,
    run: RunId,
    source: Source,
    /// The snapshot was made, and it may have been taken after the thaw: nothing is done with it.
    spoiled: bool,
}

impl<R, F> Quiesced<R, F> {
    pub fn new(inner: R, freezer: F, run: RunId, source: Source) -> Self {
        Self {
            inner,
            freezer,
            run,
            source,
            spoiled: false,
        }
    }

    /// Whether the snapshot of this run is one that must not be copied.
    pub fn spoiled(&self) -> bool {
        self.spoiled
    }
}

impl<R: SnapshotRunner, F: Freezer> SnapshotRunner for Quiesced<R, F> {
    fn inspect(&mut self, origin: &LvRef) -> Result<Inspection, RunnerError> {
        self.inner.inspect(origin)
    }

    /// Freezes, makes the snapshot and thaws, **whatever the snapshot said**. Without the machines
    /// being ready the snapshot is not made.
    fn create(&mut self, plan: &Plan) -> Result<SnapRef, RunnerError> {
        let hold = match self.freezer.freeze(self.run, &self.source) {
            Ok(Froze::Nothing) => return self.inner.create(plan),
            Ok(Froze::Ready { hold, .. }) => hold,
            Err(stop) => {
                eprintln!("sysdeck-backup-cycle: guests: {}", stop.words());
                return Err(RunnerError::Failed);
            }
        };
        let made = self.inner.create(plan);
        match hold.thaw() {
            Thawed::Thawed => {}
            Thawed::ThawFailed(count) => {
                eprintln!("sysdeck-backup-cycle: guests: {count} machines could not be thawed");
            }
            Thawed::Deadline | Thawed::Lost => {
                eprintln!(
                    "sysdeck-backup-cycle: guests: the snapshot may have been taken after the thaw"
                );
                self.spoiled = made.is_ok();
            }
        }
        made
    }

    fn activate(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        self.unless_spoiled()?;
        self.inner.activate(snap)
    }

    fn mount(&mut self, snap: &SnapRef, at: &Path, options: &str) -> Result<(), RunnerError> {
        self.unless_spoiled()?;
        self.inner.mount(snap, at, options)
    }

    fn usage(&mut self, snap: &SnapRef) -> Result<Usage, RunnerError> {
        self.inner.usage(snap)
    }

    fn unmount(&mut self, at: &Path) -> Result<(), RunnerError> {
        self.inner.unmount(at)
    }

    fn remove(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        self.inner.remove(snap)
    }
}

impl<R, F> Quiesced<R, F> {
    fn unless_spoiled(&self) -> Result<(), RunnerError> {
        if self.spoiled {
            Err(RunnerError::Failed)
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests;
