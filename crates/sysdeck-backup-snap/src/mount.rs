//! How a snapshot is mounted. Always read-only, never trusting what is in it. Measured in a VM
//! (docs/design/backups.md, "Verified in a VM"): an XFS snapshot needs `nouuid` (the same uuid as
//! its origin) and, being a read-only LV, `norecovery`; ext4 needs `noload` to stay untouched.

use crate::volume::FsKind;

pub fn options(fs: FsKind) -> &'static str {
    match fs {
        FsKind::Xfs => "ro,nouuid,norecovery,nosuid,nodev,noexec",
        FsKind::Ext4 => "ro,noload,nosuid,nodev,noexec",
    }
}
