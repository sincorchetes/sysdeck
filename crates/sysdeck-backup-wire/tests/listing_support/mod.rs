//! The rows both files of the tests of the lists build.

#![allow(clippy::unwrap_used)]

use sysdeck_backup_wire::{Kind, SnapshotRow, TreeRow};

pub fn tree_row(name: &str) -> TreeRow {
    TreeRow {
        kind: Kind::File,
        size: 7,
        id: Some("c".repeat(64)),
        name: name.to_owned(),
    }
}

pub fn snap_row(n: u64) -> SnapshotRow {
    SnapshotRow {
        id: format!("{n:064x}"),
        time: 1_800_000_000 + i64::try_from(n).unwrap(),
        host: "a host".to_owned(),
        path: "/home".to_owned(),
        paths: 1,
    }
}
