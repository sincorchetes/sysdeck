//! The call that makes a snapshot, with the guests frozen around it.
//!
//! `Quiesced` is the runner it wraps in everything but the call that makes the snapshot. **It never
//! removes anything itself**: a snapshot that must not be believed (the unit thawed before the cycle
//! asked, or said nothing) is handed back as made, and every later step that would use it (`activate`
//! and `mount` in LVM, `hold` and `mount` in ZFS, `mount_snapshot` in Btrfs) fails, so that **the
//! cleanup of the run, which is unconditional**, takes it away and reports what it cannot. A removal
//! here could block for as long as the storage is stuck and would have a say in what error the run
//! ends with. The way of freezing is one, [`Quiesced::around`], and each layer only says which call it
//! wraps and which steps are closed to a spoiled snapshot.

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

    pub(super) fn unless_spoiled(&self) -> Result<(), RunnerError> {
        if self.spoiled {
            Err(RunnerError::Failed)
        } else {
            Ok(())
        }
    }
}

impl<R, F: Freezer> Quiesced<R, F> {
    /// The one way of freezing, whatever the layer: `make` is the call that makes the snapshot, and
    /// the machines are thawed **whatever it says**. A `make` that panics drops the hold, which closes
    /// the connection, and the unit thaws. Without the machines being ready it is not called.
    pub(super) fn around<T>(
        &mut self,
        make: impl FnOnce(&mut R) -> Result<T, RunnerError>,
    ) -> Result<T, RunnerError> {
        let hold = match self.freezer.freeze(self.run, &self.source) {
            Ok(Froze::Nothing) => return make(&mut self.inner),
            Ok(Froze::Ready { hold, .. }) => hold,
            Err(stop) => {
                eprintln!("sysdeck-backup-cycle: guests: {}", stop.words());
                return Err(RunnerError::Failed);
            }
        };
        let made = make(&mut self.inner);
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
}

impl<R: SnapshotRunner, F: Freezer> SnapshotRunner for Quiesced<R, F> {
    fn inspect(&mut self, origin: &LvRef) -> Result<Inspection, RunnerError> {
        self.inner.inspect(origin)
    }

    fn create(&mut self, plan: &Plan) -> Result<SnapRef, RunnerError> {
        self.around(|inner| inner.create(plan))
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

mod btrfs;
mod zfs;

#[cfg(test)]
mod tests;
