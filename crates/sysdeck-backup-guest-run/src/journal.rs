//! `<run id>.frozen`: which machines **may be frozen** right now, written before each freeze and
//! rewritten after each thaw, and `<run id>.lock`: the proof that the run that wrote it is alive. Both
//! live in the folder of the unit, never in the folder of the unit of LVM (whose reader refuses what it
//! does not know and whose sweep removes it as junk).

use sysdeck_backup_guest::{MAX_FROZEN_BYTES, parse_frozen, render_frozen};
use sysdeck_backup_snap::RunId;
use sysdeck_libvirt::DomainUuid;

use crate::statedir::{FsError, Lock, StateDir};

/// The file is the unit's own and nobody else's business.
const MODE: u32 = 0o600;

pub(crate) const FROZEN: &str = "frozen";
pub(crate) const LOCK: &str = "lock";

/// `<run id>.<suffix>`.
pub(crate) fn file(run: RunId, suffix: &str) -> String {
    format!("{run}.{suffix}")
}

/// What is there is not a journal that can be believed: it is not a file, it is too long, or it is not
/// the text that this program writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unreadable;

pub struct Journal<'a> {
    dir: &'a StateDir,
    run: RunId,
}

impl<'a> Journal<'a> {
    pub fn new(dir: &'a StateDir, run: RunId) -> Self {
        Self { dir, run }
    }

    /// The machines that may be frozen from now on: the whole list, written atomically. An empty list
    /// is no file. **A failure here means nothing may be frozen**: nothing is made that the journal does
    /// not name.
    pub fn record(&self, machines: &[DomainUuid]) -> Result<(), FsError> {
        let name = file(self.run, FROZEN);
        if machines.is_empty() {
            return match self.dir.remove(&name) {
                Err(FsError::Io(code)) if code == rustix::io::Errno::NOENT.raw_os_error() => Ok(()),
                other => other,
            };
        }
        self.dir
            .write_atomic(&name, render_frozen(machines).as_bytes(), MODE)
    }

    /// What the file says, `None` if there is no file, and `Unreadable` for anything else that is not
    /// the text of a journal.
    pub fn read(&self) -> Result<Option<Vec<DomainUuid>>, Unreadable> {
        let max = u64::try_from(MAX_FROZEN_BYTES).unwrap_or(u64::MAX);
        match self.dir.read(&file(self.run, FROZEN), max) {
            Ok(None) => Ok(None),
            Ok(Some(text)) => parse_frozen(&text).map(Some).map_err(|_| Unreadable),
            Err(_) => Err(Unreadable),
        }
    }

    /// The lock of the run, for as long as the value lives: `Busy` if another process holds the id.
    pub fn hold(&self) -> Result<Lock, FsError> {
        self.dir.lock(&file(self.run, LOCK))
    }
}

#[cfg(test)]
mod tests;
