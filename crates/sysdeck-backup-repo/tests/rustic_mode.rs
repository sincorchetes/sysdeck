//! The library records a mode as Go does; what the repository layer says is POSIX.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;

use common::Real;
use sysdeck_backup_repo::{Repository, contract::Harness};

#[test]
fn every_special_bit_survives_and_a_plain_mode_is_the_plain_mode() {
    let mut real = Real::new();
    real.put(&[
        ("a", b"1"),
        ("b", b"2"),
        ("c", b"3"),
        ("d", b"4"),
        ("e", b"5"),
    ]);
    let src = real.source_dir();
    for (name, mode) in [
        ("a", 0o4755),
        ("b", 0o2755),
        ("c", 0o1777),
        ("d", 0o7777),
        ("e", 0o640),
    ] {
        fs::set_permissions(src.join(name), fs::Permissions::from_mode(mode)).unwrap();
    }
    let id = real.backup().id;
    let top = real.root().in_snapshot();
    for (name, mode) in [
        ("a", 0o4755),
        ("b", 0o2755),
        ("c", 0o1777),
        ("d", 0o7777),
        ("e", 0o640),
    ] {
        let said = real.repo.node(&id, &top.join(name).unwrap()).unwrap().mode;
        assert_eq!(said, mode, "{name}: {said:o} for {mode:o}");
    }
}
