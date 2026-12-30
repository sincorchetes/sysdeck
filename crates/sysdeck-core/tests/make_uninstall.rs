//! `make uninstall` takes away every file that `make install` put (with the profiles of AppArmor
//! and the window): a unit left behind points at a program that is gone, and systemd keeps
//! listing it. Both run into a folder of the test (`DESTDIR`), with empty files for the
//! programs, so nothing is built and nothing of the machine is touched.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use sysdeck_testutil::TempDir;

const MAKEFILE: &str = include_str!("../../../packaging/Makefile");

fn packaging() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging")
}

/// The programs that `install` copies from `TARGET`: each `$(TARGET)/name` that the Makefile
/// names, and the unit of each of `SERVICES`, which is its program.
fn programs() -> Vec<String> {
    let mut names: Vec<String> = MAKEFILE
        .split("$(TARGET)/")
        .skip(1)
        .map(|rest| {
            rest.chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                .collect()
        })
        .filter(|name: &String| !name.is_empty())
        .collect();
    let mut lines = MAKEFILE
        .lines()
        .skip_while(|line| !line.starts_with("SERVICES ="));
    lines.next().expect("SERVICES in the Makefile");
    for line in lines {
        let unit = line.trim().split(':').next().expect("a unit");
        names.push(unit.to_owned());
        if !line.ends_with('\\') {
            break;
        }
    }
    names.sort();
    names.dedup();
    names
}

fn make(targets: &[&str], destdir: &Path, programs: &Path) {
    let done = Command::new("make")
        .arg("-s")
        .arg("-C")
        .arg(packaging())
        .args(targets)
        .arg(format!("DESTDIR={}", destdir.display()))
        .arg(format!("TARGET={}", programs.display()))
        .output()
        .expect("make runs");
    assert!(
        done.status.success(),
        "make {targets:?}: {}",
        String::from_utf8_lossy(&done.stderr)
    );
}

/// Every file and link under `folder`; empty folders are not counted.
fn files_under(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).unwrap() {
        let entry = entry.unwrap();
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            files_under(&entry.path(), found);
        } else {
            found.push(entry.path());
        }
    }
}

#[test]
fn the_programs_of_the_makefile_are_found() {
    let programs = programs();
    for name in [
        "sysdeck",
        "sysdeck-grant",
        "sysdeck-backupd",
        "sysdeck-window",
    ] {
        assert!(programs.iter().any(|p| p == name), "{name}: {programs:?}");
    }
}

#[test]
fn uninstall_takes_away_everything_that_install_put() {
    let work = TempDir::new("make-uninstall");
    let (bin, root) = (work.path().join("bin"), work.path().join("root"));
    fs::create_dir(&bin).unwrap();
    for program in programs() {
        fs::write(bin.join(program), b"").unwrap();
    }
    make(
        &["install", "install-apparmor", "install-window"],
        &root,
        &bin,
    );
    let mut installed = Vec::new();
    files_under(&root, &mut installed);
    assert!(installed.len() > 100, "{}", installed.len());

    make(&["uninstall"], &root, &bin);
    let mut left = Vec::new();
    files_under(&root, &mut left);
    let left: Vec<_> = left
        .iter()
        .map(|path| path.strip_prefix(&root).unwrap().display().to_string())
        .collect();
    assert!(left.is_empty(), "left by `make uninstall`: {left:#?}");
}
