//! Every program of the workspace answers `-h` and `--version` through `sysdeck-cli`, or is on the
//! list of what is still to be done (step 4 of `docs/design/cli.md`). A new program is born with
//! the table, and the list can only get shorter.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};

/// The programs that do not read their command line with `sysdeck-cli` yet: the tools of the tests
/// and of the backups (step 4). Each is the path of its `main.rs` or `src/bin` file.
const EXEMPT: &[&str] = &[
    // The backup tools, run by the units of the backups with subcommands and `--bin-dir`,
    // `--mount-root`, `--volumes` that a test of the units has to fix first.
    "crates/sysdeck-backup-btrfs-run/src/bin/run.rs",
    "crates/sysdeck-backup-capture/src/bin/maintain.rs",
    "crates/sysdeck-backup-capture/src/bin/restorer.rs",
    "crates/sysdeck-backup-capture/src/main.rs",
    "crates/sysdeck-backup-custody/src/main.rs",
    "crates/sysdeck-backup-cycle/src/main.rs",
    "crates/sysdeck-backup-guest-run/src/main.rs",
    "crates/sysdeck-backup-lvm/src/bin/run.rs",
    "crates/sysdeck-backup-schedule/src/main.rs",
    "crates/sysdeck-backup-zfs-run/src/bin/run.rs",
    "crates/sysdeck-zfsd/src/bin/sysdeck-zfs-run.rs",
    // The probes of the tests, started by hand or by a test of a virtual machine.
    "crates/sysdeck-backup-lvm/src/bin/probe.rs",
    "crates/sysdeck-backup-repo/src/bin/probe.rs",
    "crates/sysdeck-libvirt-rpc/src/bin/probe.rs",
    "crates/sysdeck-owners/src/bin/sysdeck-owners-probe.rs",
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn rust_files(folder: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, found);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            found.push(path);
        }
    }
}

/// Whether the text calls `sysdeck_cli`: a line of code, not a comment, that names its path.
fn calls_cli(text: &str) -> bool {
    text.lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .any(|line| line.contains("sysdeck_cli::"))
}

fn is_test_file(path: &Path) -> bool {
    path.components().any(|part| part.as_os_str() == "tests")
        || path.file_name().is_some_and(|name| name == "tests.rs")
}

/// The programs: the `main.rs` of each crate and each file of its `src/bin`, with the folder of
/// the sources they belong to.
fn programs() -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    let crates = fs::read_dir(root().join("crates")).unwrap();
    for entry in crates.flatten() {
        let src = entry.path().join("src");
        let main = src.join("main.rs");
        if main.is_file() {
            found.push((main, src.clone()));
        }
        let mut bins = Vec::new();
        rust_files(&src.join("bin"), &mut bins);
        found.extend(bins.into_iter().map(|bin| (bin, src.clone())));
    }
    let mut programs: Vec<(String, PathBuf)> = found
        .into_iter()
        .map(|(file, src)| {
            let name = file.strip_prefix(root()).unwrap().display().to_string();
            (name, if file.ends_with("main.rs") { src } else { file })
        })
        .collect();
    programs.sort();
    programs
}

/// Whether the program reads its line with the table: a program with a `main.rs` may do it in any
/// file of its sources (`cli.rs`, `mode/cli.rs`), one of `src/bin` in its own file.
fn reads_cli(origin: &Path) -> bool {
    let mut files = Vec::new();
    if origin.is_dir() {
        rust_files(origin, &mut files);
    } else {
        files.push(origin.to_path_buf());
    }
    files
        .iter()
        .filter(|file| !is_test_file(file))
        .filter_map(|file| fs::read_to_string(file).ok())
        .any(|text| calls_cli(&text))
}

#[test]
fn every_program_reads_its_command_line_with_the_table_or_is_on_the_list() {
    let mut without = Vec::new();
    for (name, origin) in programs() {
        if !reads_cli(&origin) && !EXEMPT.contains(&name.as_str()) {
            without.push(name);
        }
    }
    assert!(
        without.is_empty(),
        "programs that do not call sysdeck_cli: {without:#?}"
    );
}

#[test]
fn the_list_only_holds_programs_that_still_have_no_table() {
    let all = programs();
    for exempt in EXEMPT {
        let Some((_, origin)) = all.iter().find(|(name, _)| name == exempt) else {
            panic!("{exempt} is on the list and is not a program any more");
        };
        assert!(
            !reads_cli(origin),
            "{exempt} calls sysdeck_cli now: take it off the list"
        );
    }
}

#[test]
fn the_reading_tells_a_call_from_a_mention() {
    assert!(calls_cli("    sysdeck_cli::plain_or_exit(\"x\", \"y\");"));
    assert!(!calls_cli("// sysdeck_cli::plain_or_exit\nfn main() {}"));
    assert!(!calls_cli("fn main() {}"));
}

#[test]
fn the_programs_of_the_workspace_are_found() {
    let names: Vec<String> = programs().into_iter().map(|(name, _)| name).collect();
    assert!(names.iter().any(|n| n.ends_with("sysdeckd/src/main.rs")));
    assert!(
        names
            .iter()
            .any(|n| n.ends_with("src/bin/sysdeck-ufw-run.rs"))
    );
    assert!(names.len() >= 50, "only {} programs found", names.len());
}
