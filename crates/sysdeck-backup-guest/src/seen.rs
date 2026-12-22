//! What the runner saw of a machine, right before the freeze.

use sysdeck_backup_snap::Source;
use sysdeck_libvirt::DomainUuid;

use crate::pin::DiskPin;

/// The disks of one machine: more is an error and not a short list (`guest_disks` has the same bound).
pub const MAX_DISKS: usize = 64;

/// Where a disk is, already resolved by whoever did the IO.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Placement {
    /// On this volume of the run.
    OnRun(Source),
    /// Known to be somewhere that is not a volume of the run (a network disk, another volume).
    OutsideRun,
    /// **Not known**: a pool whose place the XML does not say, a path that could not be resolved,
    /// a kind of disk that is not understood. It is never taken for "outside".
    Unplaced,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disk {
    pub placement: Placement,
    /// False for a CD-ROM or a read-only disk: nothing is written there, so it does not matter.
    pub writable: bool,
}

/// A machine as libvirt has it now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub uuid: DomainUuid,
    /// Its state is `Running`: only then there is an agent to ask (a paused guest has none).
    pub running: bool,
    /// The pin of its disks, read now.
    pub pin_now: DiskPin,
    pub disks: Vec<Disk>,
}
