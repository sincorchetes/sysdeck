//! `THIRD-PARTY` (docs/design/third-party.md) says no crate that the lock files do not have: a
//! version that moved or a crate that left makes it stale, and this fails until
//! `tools/third-party.sh` writes it again. It is the half of the check that needs no tool. The
//! other half, that a crate that came is listed, needs `cargo-about`: `tools/third-party.sh --check`.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// The fork of Smithay: MIT for what comes from it, so it is listed.
const FORKS: [&str; 1] = ["sysdeck-compositor "];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// `name version` of every package of a lock file.
fn locked(text: &str) -> HashSet<String> {
    let mut found = HashSet::new();
    let (mut name, mut version) = (None, None);
    for line in text.lines().chain(["[[package]]"]) {
        if line == "[[package]]" {
            if let (Some(name), Some(version)) = (name.take(), version.take()) {
                found.insert(format!("{name} {version}"));
            }
        } else if let Some(value) = line.strip_prefix("name = ") {
            name = Some(value.trim_matches('"').to_owned());
        } else if let Some(value) = line.strip_prefix("version = ") {
            version = Some(value.trim_matches('"').to_owned());
        }
    }
    found
}

/// `name version` of every crate listed under "Used by:".
fn listed(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.strip_prefix("  - "))
        .filter_map(|entry| {
            let mut words = entry.split_whitespace();
            Some(format!("{} {}", words.next()?, words.next()?))
        })
        .collect()
}

fn check(notices: &str, lock: &str, at_least: usize) {
    let notices = fs::read_to_string(root().join(notices)).unwrap();
    let lock = locked(&fs::read_to_string(root().join(lock)).unwrap());
    let listed = listed(&notices);
    assert!(
        listed.len() > at_least,
        "a list of notices that is not empty"
    );
    let stale: Vec<_> = listed
        .iter()
        .filter(|entry| !lock.contains(*entry))
        .collect();
    assert!(
        stale.is_empty(),
        "not in the lock file (run tools/third-party.sh): {stale:?}"
    );
}

#[test]
fn the_notices_of_the_workspace_are_of_what_its_lock_has() {
    check("THIRD-PARTY", "Cargo.lock", 50);
}

#[test]
fn the_notices_of_the_compositor_are_of_what_its_lock_has() {
    check(
        "crates/sysdeck-wm/THIRD-PARTY",
        "crates/sysdeck-wm/Cargo.lock",
        50,
    );
}

#[test]
fn the_notices_of_the_kiosk_are_of_what_its_lock_has() {
    check(
        "crates/sysdeck-kiosk/THIRD-PARTY",
        "crates/sysdeck-kiosk/Cargo.lock",
        20,
    );
}

#[test]
fn the_crates_of_sysdeck_are_not_listed_as_third_party_but_for_its_fork_of_smithay() {
    for path in [
        "THIRD-PARTY",
        "crates/sysdeck-wm/THIRD-PARTY",
        "crates/sysdeck-kiosk/THIRD-PARTY",
    ] {
        let notices = fs::read_to_string(root().join(path)).unwrap();
        let ours: Vec<_> = listed(&notices)
            .into_iter()
            .filter(|entry| {
                entry.starts_with("sysdeck-") && !FORKS.iter().any(|fork| entry.starts_with(fork))
            })
            .collect();
        assert!(ours.is_empty(), "{path}: {ours:?}");
    }
}

#[test]
fn what_is_read_from_a_lock_file_and_from_the_notices_has_the_shape_it_is_taken_for() {
    let lock = "[[package]]\nname = \"a\"\nversion = \"1.0.0\"\n\n[[package]]\nname = \"b\"\nversion = \"2.0.0\"\nsource = \"x\"\n";
    assert_eq!(
        locked(lock),
        HashSet::from(["a 1.0.0".to_owned(), "b 2.0.0".to_owned()])
    );
    let notices = "Used by:\n  - a 1.0.0  https://example.org\n  - b 2.0.0\nnot a line\n";
    assert_eq!(listed(notices), ["a 1.0.0", "b 2.0.0"]);
}
