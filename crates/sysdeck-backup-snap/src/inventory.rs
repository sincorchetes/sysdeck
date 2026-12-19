//! What the sweep reads of the live system: which volumes exist, and which runs are alive. Both
//! are asked every time and never remembered, and neither is the journal, which only says where a
//! run meant to look.

use std::path::PathBuf;

use crate::{
    error::RunnerError,
    name::{LvmName, RunId},
    volume::LvUuid,
};

/// A logical volume as one live read shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub vg: LvmName,
    pub lv: LvmName,
    pub uuid: LvUuid,
    /// Carries the tag `sysdeck_backup`.
    pub tagged: bool,
    /// Where it is mounted, in the namespace of the sweep.
    pub mounted_at: Option<PathBuf>,
}

/// The listing of the volumes. A real one is bounded before it allocates.
pub trait Inventory {
    /// The snapshots of the system: `lvs` of every volume that has an origin.
    fn list(&mut self) -> Result<Vec<Seen>, RunnerError>;
    /// One volume read again, right before it is acted on.
    fn find(&mut self, vg: &LvmName, lv: &LvmName) -> Result<Option<Seen>, RunnerError>;
}

/// Whether a run is still alive. A real one is a lock that the driver of a run takes **before**
/// anything else and holds until it ends: the kernel lets go of it when the process dies, so a
/// killed run reads as not alive, and nothing a run made can be swept while it lives.
pub trait Liveness {
    /// `Err` when it cannot be told: the sweep then leaves the run alone.
    fn holds(&mut self, run: RunId) -> Result<bool, RunnerError>;
}
