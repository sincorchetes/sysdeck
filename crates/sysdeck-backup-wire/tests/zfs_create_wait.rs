#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The call that makes a snapshot of a dataset may wait less than the others, and only that one.

mod common;
mod zfs_support;

use std::time::{Duration, Instant};

use common::Script;
use sysdeck_backup_snap::RunnerError;
use sysdeck_backup_wire::SocketZfs;
use sysdeck_backup_zfs::ZfsRunner;
use zfs_support::{dataset, name};

#[test]
fn the_call_that_makes_a_snapshot_may_wait_less_than_the_others_and_only_that_one() {
    let hanging = || Script {
        reply: vec![],
        hang: true,
    };
    let mut runner = SocketZfs::new(hanging(), Duration::from_secs(3))
        .with_create_wait(Duration::from_millis(300));
    let started = Instant::now();
    assert_eq!(
        runner.create(&dataset(), &name()).err(),
        Some(RunnerError::TimedOut)
    );
    assert!(
        started.elapsed() < Duration::from_millis(1_500),
        "{:?}",
        started.elapsed()
    );

    let started = Instant::now();
    assert_eq!(
        runner.inspect(&dataset()).err(),
        Some(RunnerError::TimedOut)
    );
    assert!(
        started.elapsed() >= Duration::from_millis(2_500),
        "{:?}",
        started.elapsed()
    );
}
