//! What the tests of a run share: a dataset, its guid, a ZFS in memory and the way to run on it.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use sysdeck_backup_snap::{Capture, Copied, FakeCapture, Receipt, RunId, ZfsName};
use sysdeck_backup_zfs::{CanMount, Config, Cycle, FakeZfs, Inspection, Limits, Report, Request};

pub const GUID: u64 = 4242;
pub const RUN: u64 = 0xab;

pub fn dataset() -> ZfsName {
    ZfsName::new("tank/home").unwrap()
}

pub fn plain() -> Inspection {
    Inspection {
        filesystem: true,
        guid: GUID,
        available: 10 * 1024 * 1024 * 1024,
        canmount: CanMount::On,
        encrypted: false,
        key_loaded: false,
    }
}

pub fn zfs() -> FakeZfs {
    FakeZfs::new().with_dataset(&dataset(), plain())
}

pub fn config() -> Config {
    Config {
        run_dir: PathBuf::from("/run/sysdeck-backup"),
        limits: Limits::default(),
    }
}

pub fn request() -> Request {
    Request {
        dataset: dataset(),
        pin: GUID,
        run: RunId::new(RUN),
        now: 1_800_000_000,
    }
}

pub fn run_with(zfs: &mut FakeZfs, capture: &mut impl Capture) -> Report {
    Cycle {
        config: &config(),
        runner: zfs,
        capture,
    }
    .run(&request())
}

pub fn receipt() -> Copied {
    Copied::Snapshot(Receipt::new(&"a".repeat(64)).unwrap())
}

pub fn good() -> FakeCapture {
    let mut capture = FakeCapture::new(0);
    capture.end = Ok(receipt());
    capture
}

pub fn steps(zfs: &FakeZfs) -> Vec<String> {
    zfs.log
        .iter()
        .map(|l| l.split(' ').next().unwrap().to_owned())
        .collect()
}
