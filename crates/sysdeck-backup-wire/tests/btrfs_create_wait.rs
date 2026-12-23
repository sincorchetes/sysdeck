#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The call that makes a snapshot of a subvolume may wait less than the others, and only that one.

mod btrfs_support;
mod common;

use std::time::{Duration, Instant};

use btrfs_support::{FS, HOME, fs, name, subvolume, top, uuid};
use common::Script;
use sysdeck_backup_btrfs::{BtrfsRunner, Pin};
use sysdeck_backup_snap::RunnerError;
use sysdeck_backup_wire::SocketBtrfs;

#[test]
fn the_call_that_makes_a_snapshot_may_wait_less_than_the_others_and_only_that_one() {
    let _ = FS;
    let hanging = || Script {
        reply: vec![],
        hang: true,
    };
    let source = Pin {
        id: 256,
        uuid: uuid(HOME),
    };
    let mut runner = SocketBtrfs::new(hanging(), Duration::from_secs(3))
        .with_create_wait(Duration::from_millis(300));
    let started = Instant::now();
    assert_eq!(
        runner
            .create(&top(), &fs(), &subvolume(), &source, &name())
            .err(),
        Some(RunnerError::TimedOut)
    );
    assert!(
        started.elapsed() < Duration::from_millis(1_500),
        "{:?}",
        started.elapsed()
    );

    let started = Instant::now();
    assert_eq!(
        runner.inspect(&top(), &fs(), &subvolume()).err(),
        Some(RunnerError::TimedOut)
    );
    assert!(
        started.elapsed() >= Duration::from_millis(2_500),
        "{:?}",
        started.elapsed()
    );
}
