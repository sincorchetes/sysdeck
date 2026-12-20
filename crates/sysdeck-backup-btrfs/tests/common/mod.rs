//! What the tests share: identities, and the text that `btrfs` printed in the machine
//! (`btrfs-progs` 7.3, `docs/design/backups.md`, "Btrfs, X2"), as it was printed.

#![allow(
    dead_code,
    unused_imports,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

use std::path::PathBuf;

use sysdeck_backup_btrfs::{
    Config, Cycle, FakeBtrfs, Inspection, Limits, Report, Request, SnapRef, SubvolUuid,
};
use sysdeck_backup_snap::{
    Capture, Copied, FakeCapture, FsUuid, Receipt, RunId, SnapshotName, SubvolumePath,
};

pub const FS: &str = "d850e6f5-459f-44da-b3be-9a0168fd2c10";
pub const HOME: &str = "1aa71392-2c05-d64a-a03f-37245336b958";
pub const NESTED: &str = "bdfda24d-1100-5249-9a6c-ecf59ca85445";
pub const SNAP: &str = "01f21dd2-2be3-bf40-afdf-93d0f5391a09";
pub const RUN: u64 = 0xab;
pub const NAME: &str = "sysdeck-bak-20270115T080000Z-00000000000000ab";
pub const NOW: u64 = 1_800_000_000;
pub const RUN_DIR: &str = "/run/sysdeck-backup-mnt";

pub fn fs() -> FsUuid {
    FsUuid::new(FS).unwrap()
}

pub fn path(text: &str) -> SubvolumePath {
    SubvolumePath::new(text).unwrap()
}

pub fn uuid(text: &str) -> SubvolUuid {
    SubvolUuid::new(text).unwrap()
}

pub fn name() -> SnapshotName {
    SnapshotName::new(NOW, RunId::new(RUN)).unwrap()
}

pub fn top() -> PathBuf {
    PathBuf::from(format!("{RUN_DIR}/00000000000000ab-top"))
}

/// `@home`, whole and with room.
pub fn plain() -> Inspection {
    Inspection {
        id: 256,
        uuid: uuid(HOME),
        writable: true,
        missing: 0,
        free: 10 << 30,
        unallocated: 10 << 30,
        metadata_free: 1 << 30,
        nested: 0,
        mounted_inside: 0,
    }
}

pub fn btrfs() -> FakeBtrfs {
    FakeBtrfs::new().with_subvolume(&fs(), &path("@home"), plain())
}

pub fn config() -> Config {
    Config {
        run_dir: PathBuf::from(RUN_DIR),
        limits: Limits::default(),
    }
}

pub fn request() -> Request {
    Request {
        fs: fs(),
        subvolume: path("@home"),
        pin: uuid(HOME),
        run: RunId::new(RUN),
        now: NOW,
    }
}

pub fn receipt() -> Copied {
    Copied::Snapshot(Receipt::new(&"a".repeat(64)).unwrap())
}

pub fn good() -> FakeCapture {
    let mut capture = FakeCapture::new(0);
    capture.end = Ok(receipt());
    capture
}

pub fn run_with(btrfs: &mut FakeBtrfs, capture: &mut impl Capture) -> Report {
    Cycle {
        config: &config(),
        runner: btrfs,
        capture,
    }
    .run(&request())
}

pub fn snap_ref(run: u64, id: u64) -> SnapRef {
    SnapRef {
        fs: fs(),
        name: SnapshotName::new(NOW, RunId::new(run)).unwrap(),
        id,
        uuid: uuid(SNAP),
        parent: uuid(HOME),
    }
}

pub fn steps(btrfs: &FakeBtrfs) -> Vec<String> {
    btrfs
        .log
        .iter()
        .map(|l| l.split(' ').next().unwrap().to_owned())
        .collect()
}

// --- what `btrfs` printed -----------------------------------------------------------------------

pub const SHOW_HOME: &str = "@home
        Name:                   @home
        UUID:                   1aa71392-2c05-d64a-a03f-37245336b958
        Parent UUID:            -
        Received UUID:          -
        Creation time:          2026-12-20 20:24:09 +0000
        Subvolume ID:           256
        Generation:             9
        Gen at creation:        9
        Parent ID:              5
        Top level ID:           5
        Flags:                  -
        Send transid:           0
        Send time:              -
        Receive transid:        0
        Receive time:           -
        Snapshot(s):
        Quota group:            n/a
";

pub fn show_snapshot(parent: &str, flags: &str, id: u64, uuid: &str) -> String {
    format!(
        ".sysdeck-backup/{NAME}
        Name:                   {NAME}
        UUID:                   {uuid}
        Parent UUID:            {parent}
        Received UUID:          -
        Creation time:          2026-12-20 20:24:09 +0000
        Subvolume ID:           {id}
        Generation:             10
        Gen at creation:        10
        Parent ID:              5
        Top level ID:           5
        Flags:                  {flags}
        Send transid:           0
        Send time:              -
        Receive transid:        0
        Receive time:           -
        Snapshot(s):
        Quota group:            n/a
"
    )
}

/// One line of `subvolume list -u -q -R`, with the columns as they are padded.
pub fn listed(id: u64, parent: &str, uuid: &str, path: &str) -> String {
    format!(
        "ID {id} gen 10 top level 5 parent_uuid {parent:<36} received_uuid {:<36} uuid {uuid} path {path}\n",
        "-"
    )
}

pub const USAGE: &str = "Overall:
    Device size:                        1073741824
    Device allocated:                    258342912
    Device unallocated:                  815398912
    Device missing:                              0
    Device slack:                                0
    Used:                                   458752
    Free (estimated):                    474808320      (min: 474808320)
    Free (statfs, df):                   473759744
    Data ratio:                               2.00
    Metadata ratio:                           2.00
    Global reserve:                        6029312      (used: 0)
    Multiple profiles:                          no

Data,RAID1: Size:67108864, Used:0 (0.00%)
   /dev/vdb       67108864
   /dev/vdc       67108864

Metadata,RAID1: Size:53673984, Used:212992 (0.40%)
   /dev/vdb       53673984
   /dev/vdc       53673984

System,RAID1: Size:8388608, Used:16384 (0.20%)
   /dev/vdb        8388608
   /dev/vdc        8388608

Unallocated:
   /dev/vdb      407699456
   /dev/vdc      407699456
";

/// The table of mounts of a machine: the top level mounted by a run, the subvolume `@home` mounted at
/// `/home`, and what else.
pub fn table(extra: &str) -> String {
    format!(
        "36 29 0:30 / /run rw,nosuid shared:5 - tmpfs tmpfs rw
58 62 0:54 / {RUN_DIR}/00000000000000ab-top rw,relatime shared:253 - btrfs /dev/vdb rw,discard=async,space_cache=v2,subvolid=5,subvol=/
60 62 0:55 /@home /home rw,relatime shared:254 - btrfs /dev/vdb rw,discard=async,space_cache=v2,subvolid=256,subvol=/@home
{extra}"
    )
}

mod runner;
pub use runner::*;
