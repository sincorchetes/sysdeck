//! No `unsafe` of ours outside `sysdeck-pam` (AGENTS.md, "Security"), checked by the compiler and, here, that
//! the compiler is asked: every crate takes the lint of the workspace or has one of its own, and nothing
//! outside `sysdeck-pam` lifts it.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn crates() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(root().join("crates"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.join("Cargo.toml").is_file())
        .collect();
    dirs.sort();
    dirs
}

fn name(dir: &Path) -> String {
    dir.file_name().unwrap().to_string_lossy().into_owned()
}

fn manifest(dir: &Path) -> String {
    fs::read_to_string(dir.join("Cargo.toml")).unwrap()
}

/// The lines of `[section]`, up to the next one.
fn section<'a>(text: &'a str, header: &str) -> Vec<&'a str> {
    text.lines()
        .skip_while(|line| line.trim() != header)
        .skip(1)
        .take_while(|line| !line.trim_start().starts_with('['))
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect()
}

fn forbids_by_itself(text: &str) -> bool {
    section(text, "[lints.rust]").contains(&"unsafe_code = \"forbid\"")
}

#[test]
fn the_workspace_forbids_unsafe_code() {
    let text = fs::read_to_string(root().join("Cargo.toml")).unwrap();
    assert!(
        section(&text, "[workspace.lints.rust]").contains(&"unsafe_code = \"forbid\""),
        "the lint of the workspace"
    );
}

#[test]
fn every_crate_takes_that_lint_or_forbids_by_itself_and_only_pam_is_the_exception() {
    let mut without = Vec::new();
    for dir in crates() {
        let text = manifest(&dir);
        let takes = section(&text, "[lints]").contains(&"workspace = true");
        if name(&dir) == "sysdeck-pam" {
            assert!(
                !takes,
                "pam has lints of its own: its unsafe is allowed by hand"
            );
            assert!(!forbids_by_itself(&text), "and `forbid` would not let it");
        } else if !takes && !forbids_by_itself(&text) {
            without.push(name(&dir));
        }
    }
    assert!(without.is_empty(), "no lint against unsafe in: {without:?}");
}

#[test]
fn a_crate_with_lints_of_its_own_does_not_also_take_the_ones_of_the_workspace() {
    // Cargo refuses `[lints] workspace = true` next to another table of lints: a crate that has its own
    // must forbid `unsafe` in them (checked above), so the two never go together.
    for dir in crates() {
        let text = manifest(&dir);
        let takes = section(&text, "[lints]").contains(&"workspace = true");
        let own = text.lines().any(|line| line.trim().starts_with("[lints."));
        assert!(!(takes && own), "{}", name(&dir));
    }
}

/// The `.rs` files under `dir`, without `target`.
fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n != "target") {
                sources(&path, found);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn no_source_outside_pam_lifts_the_lint_or_has_an_unsafe_block() {
    let mut found = Vec::new();
    for dir in crates().into_iter().filter(|d| name(d) != "sysdeck-pam") {
        sources(&dir, &mut found);
    }
    let mut offenders = Vec::new();
    for file in &found {
        for (number, line) in fs::read_to_string(file).unwrap().lines().enumerate() {
            let code = line.trim_start();
            let lifts = code.starts_with('#')
                && (code.contains("allow(unsafe_code") || code.contains("expect(unsafe_code"));
            let unsafe_code = !code.starts_with("//")
                && !code.contains('"')
                && (code.contains("unsafe {")
                    || code.contains("unsafe fn ")
                    || code.contains("unsafe impl"));
            if lifts || unsafe_code {
                offenders.push(format!(
                    "{}:{}",
                    file.strip_prefix(root()).unwrap().display(),
                    number + 1
                ));
            }
        }
    }
    assert!(
        found.len() > 500,
        "the sources were found ({})",
        found.len()
    );
    assert!(offenders.is_empty(), "{offenders:?}");
}
