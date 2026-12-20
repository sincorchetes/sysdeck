//! What the tests of the protocol of ZFS share: a dataset, a snapshot of ours and a ZFS in memory.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_snap::{SnapshotName, ZfsName};
use sysdeck_backup_zfs::{CanMount, FakeZfs, Inspection, SnapRef, Snapshot};

pub const SNAP: &str = "sysdeck-bak-20270115T080000Z-00000000000000ab";

pub fn dataset() -> ZfsName {
    ZfsName::new("tank/home").unwrap()
}

pub fn name() -> SnapshotName {
    SnapshotName::parse(SNAP).unwrap()
}

pub fn snap(guid: u64) -> SnapRef {
    SnapRef {
        snapshot: Snapshot::new(dataset(), name()),
        guid,
    }
}

pub fn plain(guid: u64) -> Inspection {
    Inspection {
        filesystem: true,
        guid,
        available: 1 << 40,
        canmount: CanMount::On,
        encrypted: false,
        key_loaded: false,
    }
}

pub const LINE: &str = "dataset=tank/home name=sysdeck-bak-20270115T080000Z-00000000000000ab";

pub fn world() -> FakeZfs {
    FakeZfs::new().with_dataset(&dataset(), plain(5))
}
