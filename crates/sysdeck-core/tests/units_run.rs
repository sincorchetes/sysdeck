//! Every unit that says `ProtectSystem=strict` also says that `/run` is read-only.
//!
//! `ProtectSystem=strict` makes the whole file system read-only but `/dev`, `/proc` and `/sys`.
//! Next to `ProtectKernelTunables=`, `ProtectControlGroups=` or `ProtectProc=` (or
//! `MountAPIVFS=`), systemd mounts `/run` again as one of the file systems of the kernel, and it
//! is writable: measured on systemd 262 (`docs/design/security-audit.md`), where a unit with any
//! of them wrote `/run/systemd` of the host. A unit of root can then leave a unit file there. So
//! the line is asked of every strict unit, whether it has one of the three today or not, and what
//! a unit writes under `/run` has to be named in `ReadWritePaths=` or be its `RuntimeDirectory=`.

use std::{fs, path::Path};

const FOLDERS: [&str; 3] = [
    "packaging/systemd",
    "packaging/user",
    "packaging/login/units",
];

/// The settings of a unit: its lines that are not comments, sections or blank.
fn settings(text: &str) -> Vec<(&str, &str)> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#') && !line.starts_with('['))
        .filter_map(|line| line.split_once('='))
        .collect()
}

fn units() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found = Vec::new();
    for folder in FOLDERS {
        for entry in fs::read_dir(root.join(folder)).expect("a folder of units") {
            let path = entry.expect("an entry").path();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if name.contains(".service") {
                let text = fs::read_to_string(&path).expect("a unit");
                found.push((format!("{folder}/{name}"), text));
            }
        }
    }
    found
}

fn is_strict(text: &str) -> bool {
    settings(text).contains(&("ProtectSystem", "strict"))
}

fn says_run_is_read_only(text: &str) -> bool {
    settings(text)
        .iter()
        .filter(|(key, _)| *key == "ReadOnlyPaths")
        .any(|(_, value)| value.split_whitespace().any(|path| path == "/run"))
}

#[test]
fn every_strict_unit_says_that_run_is_read_only() {
    let strict: Vec<_> = units()
        .into_iter()
        .filter(|(_, text)| is_strict(text))
        .collect();
    // If the folders moved, the test must not pass for having read nothing.
    assert!(strict.len() >= 30, "only {} strict units", strict.len());
    let without: Vec<&str> = strict
        .iter()
        .filter(|(_, text)| !says_run_is_read_only(text))
        .map(|(name, _)| name.as_str())
        .collect();
    assert!(without.is_empty(), "/run is writable in {without:?}");
}

#[test]
fn what_a_strict_unit_writes_under_run_is_a_folder_or_a_file_and_never_run_itself() {
    for (name, text) in units().into_iter().filter(|(_, text)| is_strict(text)) {
        for (_, value) in settings(&text)
            .iter()
            .filter(|(key, _)| *key == "ReadWritePaths")
        {
            for path in value.split_whitespace() {
                let path = path.trim_start_matches('-');
                assert!(
                    path != "/run" && path != "/run/" && path != "%t",
                    "{name} writes {path}"
                );
            }
        }
    }
}

#[test]
fn the_rule_reads_a_unit_as_systemd_does() {
    let unit = "[Service]\n# ReadOnlyPaths=/run\nProtectSystem=strict\nReadOnlyPaths=/dev /run\n";
    assert!(is_strict(unit) && says_run_is_read_only(unit));
    assert!(!says_run_is_read_only(
        "ProtectSystem=strict\n# ReadOnlyPaths=/run\n"
    ));
    assert!(!says_run_is_read_only(
        "ProtectSystem=strict\nReadOnlyPaths=/run/lock\n"
    ));
    assert!(!says_run_is_read_only(
        "ProtectSystem=strict\nReadWritePaths=/run\n"
    ));
    assert!(!is_strict("ProtectSystem=full\n# ProtectSystem=strict\n"));
}
