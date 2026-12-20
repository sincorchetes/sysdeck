//! The list of volumes that may be backed up, applied by the class that makes snapshots. The
//! list is a file of root's; the driver of a run is not asked what it may copy, it is told. A
//! volume that is not in it is refused **before** any command is run, whoever sent the request.
//!
//! Only the two calls that name an origin are held to it (`inspect` and `create`): what a snapshot
//! does afterwards (activate, mount, read, remove) is decided by its own name, tag and uuid, so
//! that a volume taken off the list can still have its snapshots cleaned up.

use std::io::Read;
use std::path::Path;

use sysdeck_backup_snap::{
    Inspection, Inventory, LvRef, LvmName, Plan, RunnerError, Seen, SnapRef, SnapshotRunner, Usage,
    VolumeList,
};

use crate::files;

/// A list is a few lines; this is far more than any.
const MAX_FILE: u64 = 64 * 1024;

/// The file as a list. A file that is not there, is too long or has a line that is not a volume is
/// an error: the class then serves nothing, which is the safe answer.
pub fn load(path: &Path) -> Result<VolumeList, RunnerError> {
    let mut text = String::new();
    files::open(path, false)
        .map_err(|_| RunnerError::Failed)?
        .take(MAX_FILE + 1)
        .read_to_string(&mut text)
        .map_err(|_| RunnerError::Failed)?;
    if text.len() as u64 > MAX_FILE {
        return Err(RunnerError::Failed);
    }
    VolumeList::parse_sources(&text).map_err(|_| RunnerError::Failed)
}

pub struct Allowed<R> {
    inner: R,
    volumes: VolumeList,
}

impl<R> Allowed<R> {
    pub fn new(inner: R, volumes: VolumeList) -> Self {
        Self { inner, volumes }
    }

    fn permits(&self, vg: &LvmName, lv: &LvmName) -> Result<(), RunnerError> {
        if self.volumes.contains(vg, lv) {
            Ok(())
        } else {
            Err(RunnerError::Failed)
        }
    }
}

impl<R: SnapshotRunner> SnapshotRunner for Allowed<R> {
    fn inspect(&mut self, origin: &LvRef) -> Result<Inspection, RunnerError> {
        self.permits(&origin.vg, &origin.lv)?;
        self.inner.inspect(origin)
    }

    fn create(&mut self, plan: &Plan) -> Result<SnapRef, RunnerError> {
        self.permits(&plan.origin.vg, &plan.origin.lv)?;
        self.inner.create(plan)
    }

    fn activate(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        self.inner.activate(snap)
    }

    fn mount(&mut self, snap: &SnapRef, at: &Path, options: &str) -> Result<(), RunnerError> {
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

impl<R: Inventory> Inventory for Allowed<R> {
    fn list(&mut self) -> Result<Vec<Seen>, RunnerError> {
        self.inner.list()
    }

    fn find(&mut self, vg: &LvmName, lv: &LvmName) -> Result<Option<Seen>, RunnerError> {
        self.inner.find(vg, lv)
    }
}
