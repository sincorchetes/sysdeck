//! Rules about what this crate may do with the library, pinned by reading the sources
//! (`docs/design/backups.md`, "Built / Verified, step 1", conditions of branch A):
//! the library's `restore` is never called, its pins are exact and its features are off, and no
//! other crate of the workspace names it.

use std::{
    fs,
    path::{Path, PathBuf},
};

/// Names of the library's restore machinery: its writer follows symlinks, makes device nodes
/// and applies setuid modes. Spelled in pieces so that this file does not contain them.
fn forbidden() -> Vec<String> {
    [
        "restore(",
        "prepare_restore",
        "LocalDestination",
        "RestoreOptions",
        "RestorePlan",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect()
}

fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(rust_files(&path));
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
    found
}

/// The lines of `text` that are code or doc, not a `//` comment, containing a forbidden name.
fn offending(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .filter(|l| forbidden().iter().any(|f| l.contains(f.as_str())))
        .map(str::to_owned)
        .collect()
}

fn here() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn the_scan_finds_what_it_looks_for() {
    assert_eq!(offending("repo.restore(plan, dest);").len(), 1);
    assert_eq!(offending("let d = LocalDestination::new();").len(), 1);
    assert!(offending("// the library's restore( writes").is_empty());
    assert!(offending("fn list_dir() {}").is_empty());
}

#[test]
fn the_library_restore_is_never_called() {
    let files = rust_files(&here().join("src"));
    assert!(files.len() > 10, "the scan must see the sources");
    for file in files {
        let found = offending(&fs::read_to_string(&file).unwrap());
        assert!(found.is_empty(), "{file:?}: {found:?}");
    }
}

#[test]
fn the_pins_are_exact_and_the_features_are_off() {
    let manifest = fs::read_to_string(here().join("Cargo.toml")).unwrap();
    let line = |name: &str| {
        manifest
            .lines()
            .find(|l| l.starts_with(name))
            .unwrap_or_else(|| panic!("{name}"))
            .to_owned()
    };
    assert!(line("rustic_core").contains("\"=0.14.0\""));
    let backend = line("rustic_backend");
    assert!(backend.contains("\"=0.8.0\"") && backend.contains("default-features = false"));
    assert!(!line("rustic_core").contains("features"));
}

#[test]
fn only_this_crate_names_the_library() {
    let crates = here().parent().unwrap().to_owned();
    for entry in fs::read_dir(&crates).unwrap() {
        let dir = entry.unwrap().path();
        if dir == here() || !dir.join("Cargo.toml").exists() {
            continue;
        }
        let manifest = fs::read_to_string(dir.join("Cargo.toml")).unwrap();
        assert!(!manifest.contains("rustic_"), "{dir:?}");
        for file in rust_files(&dir.join("src")) {
            let text = fs::read_to_string(&file).unwrap();
            assert!(
                !text.contains("rustic_core") && !text.contains("rustic_backend"),
                "{file:?}"
            );
        }
    }
}
