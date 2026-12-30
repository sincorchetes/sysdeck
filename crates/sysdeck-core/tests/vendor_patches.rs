//! The two crates with a fix of ours (vendor/README.md) are the ones in `vendor/`, not the ones of
//! crates.io: a `cargo update` that moved past the version of the copy would leave the patch
//! unused, with no more than a warning, and the fix would be gone (S-04: the descriptors of the
//! seat; S-08 and F1 of kiosk-audit.md: a null string panicked the server). A package from
//! crates.io has a `source` in the lock file; one from a path has none.

#![allow(clippy::expect_used)]

use std::{fs, path::Path};

/// `(lock file, crate)`: where each patched crate is used.
const PATCHED: [(&str, &str); 3] = [
    ("Cargo.lock", "wayland-backend"),
    ("crates/sysdeck-kiosk/Cargo.lock", "wayland-backend"),
    ("crates/sysdeck-kiosk/Cargo.lock", "libseat"),
];

fn read(path: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(path)).expect(path)
}

/// The `[[package]]` blocks of a lock file named `name`, as text.
fn packages<'a>(lock: &'a str, name: &str) -> Vec<&'a str> {
    let wanted = format!("name = \"{name}\"\n");
    lock.split("[[package]]\n")
        .filter(|block| block.starts_with(&wanted))
        .collect()
}

fn value<'a>(block: &'a str, key: &str) -> Option<&'a str> {
    block
        .lines()
        .find_map(|line| line.strip_prefix(&format!("{key} = ")))
        .map(|value| value.trim_matches('"'))
}

/// The version of the copy in `vendor/`.
fn vendored_version(name: &str) -> String {
    let manifest = read(&format!("vendor/{name}/Cargo.toml"));
    let package = manifest
        .split("[package]")
        .nth(1)
        .expect("a [package] section");
    value(package, "version").expect("a version").to_owned()
}

#[test]
fn every_patched_crate_is_the_copy_in_vendor() {
    for (lock, name) in PATCHED {
        let text = read(lock);
        let found = packages(&text, name);
        assert_eq!(found.len(), 1, "{lock}: one {name}, {found:?}");
        let block = found.first().expect("one");
        assert_eq!(
            value(block, "source"),
            None,
            "{lock}: {name} comes from crates.io, not vendor/{name}: the patch is not used"
        );
        assert_eq!(
            value(block, "version"),
            Some(vendored_version(name).as_str()),
            "{lock}: {name}"
        );
    }
}

#[test]
fn a_package_of_crates_io_is_told_from_one_of_a_path() {
    let lock = "[[package]]\nname = \"a\"\nversion = \"1.0.0\"\nsource = \"registry+x\"\n\n[[package]]\nname = \"ab\"\nversion = \"2.0.0\"\n";
    let a = packages(lock, "a");
    assert_eq!(a.len(), 1);
    assert_eq!(value(a[0], "source"), Some("registry+x"));
    let ab = packages(lock, "ab");
    assert_eq!(value(ab[0], "source"), None);
    assert_eq!(value(ab[0], "version"), Some("2.0.0"));
}
