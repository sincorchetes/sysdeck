//! What the tests of the protocol of Btrfs share: a file system, a subvolume, a snapshot of ours and a
//! Btrfs in memory.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use sysdeck_backup_btrfs::{FakeBtrfs, Inspection, Pin, SnapRef, SubvolUuid};
use sysdeck_backup_snap::{FsUuid, SnapshotName, SubvolumePath};

pub const FS: &str = "d850e6f5-459f-44da-b3be-9a0168fd2c10";
pub const HOME: &str = "1aa71392-2c05-d64a-a03f-37245336b958";
pub const SNAPU: &str = "01f21dd2-2be3-bf40-afdf-93d0f5391a09";
pub const NAME: &str = "sysdeck-bak-20270115T080000Z-00000000000000ab";
pub const TOP: &str = "/run/sysdeck-backup-mnt/00000000000000ab-top";
pub const AT: &str = "/run/sysdeck-backup-mnt/00000000000000ab";

pub fn fs() -> FsUuid {
    FsUuid::new(FS).unwrap()
}

pub fn uuid(text: &str) -> SubvolUuid {
    SubvolUuid::new(text).unwrap()
}

pub fn subvolume() -> SubvolumePath {
    SubvolumePath::new("@home").unwrap()
}

pub fn name() -> SnapshotName {
    SnapshotName::parse(NAME).unwrap()
}

pub fn top() -> PathBuf {
    PathBuf::from(TOP)
}

pub fn at() -> PathBuf {
    PathBuf::from(AT)
}

pub fn snap(id: u64) -> SnapRef {
    SnapRef {
        fs: fs(),
        name: name(),
        id,
        uuid: uuid(SNAPU),
        parent: uuid(HOME),
    }
}

pub fn pin() -> Pin {
    Pin {
        id: 256,
        uuid: uuid(HOME),
    }
}

pub fn plain() -> Inspection {
    Inspection {
        id: 256,
        uuid: uuid(HOME),
        writable: true,
        missing: 0,
        free: 1 << 40,
        unallocated: 1 << 39,
        metadata_free: 1 << 30,
        nested: 0,
        mounted_inside: 0,
    }
}

/// `fs= name= id= uuid= parent=` of the snapshot `snap(id)`.
pub fn snap_fields(id: u64) -> String {
    format!("fs={FS} name={NAME} id={id} uuid={SNAPU} parent={HOME}")
}

pub fn world() -> FakeBtrfs {
    FakeBtrfs::new().with_subvolume(&fs(), &subvolume(), plain())
}
