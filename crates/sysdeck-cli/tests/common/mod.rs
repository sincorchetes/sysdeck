//! What the tests of the units share: the lines of `packaging/` and `nix/` that start a program,
//! and what follows the name of the program on one.

#![allow(clippy::unwrap_used, dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn files(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, found);
        } else {
            found.push(path);
        }
    }
}

/// What follows `program` on a line that starts it, if the line does: the unit text of the
/// arguments, with the quote and the `;` of a Nix string taken off.
pub fn arguments_of<'a>(line: &'a str, program: &str) -> Option<&'a str> {
    let at = line.find(&format!("/{program}"))? + 1 + program.len();
    let rest = line.get(at..)?;
    // `sysdeckd` is not `sysdeckd-x` nor `sysdeckd.service`: the name ends here.
    if rest.starts_with(|c: char| c.is_ascii_alphanumeric() || "-_.".contains(c)) {
        return None;
    }
    Some(rest.trim().trim_end_matches([';', '"', '\'']).trim())
}

/// The path and the text of each line of a unit that starts a program.
pub fn lines_that_start_programs() -> Vec<(String, String)> {
    let mut found = Vec::new();
    files(&root().join("packaging"), &mut found);
    files(&root().join("nix"), &mut found);
    let mut lines = Vec::new();
    for path in found {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let is_nix = path.extension().is_some_and(|ext| ext == "nix");
        for line in text.lines() {
            let starts = line.trim_start().starts_with("Exec")
                || (is_nix && line.contains("serviceConfig.ExecStart"));
            if starts {
                lines.push((path.display().to_string(), line.to_owned()));
            }
        }
    }
    lines
}
