//! Reading the machine: `/proc`, `/sys` and `os-release`, read-only, with no process spawned.
//!
//! The kernel makes these files readable by anyone, so nothing here needs a privilege. They are
//! still untrusted (a container or a hostile `os-release` can say anything): every file is read
//! up to a small size, only regular files are opened, the number of entries is bounded, and what
//! is kept is cleaned of control characters and cut.

use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use crate::{
    model::{Cpu, Info, Os, Status, Vulnerability, clean},
    packages,
};

const MAX_OS_RELEASE: u64 = 8 * 1024;
const MAX_CPUINFO: u64 = 64 * 1024;
const MAX_CMDLINE: u64 = 4 * 1024;
const MAX_FILE: u64 = 512;
/// Most lines of `os-release` looked at, and most processors counted.
const MAX_LINES: usize = 100;
const MAX_THREADS: usize = 4096;
/// Most vulnerabilities listed, and the longest name taken.
const MAX_VULNERABILITIES: usize = 64;
const MAX_NAME: usize = 40;

/// Up to `most` bytes of a regular file, as text; `None` if it cannot be read.
fn text(path: &Path, most: u64) -> Option<String> {
    let file = File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(most).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn under(root: &Path, path: &str) -> PathBuf {
    root.join(path)
}

/// The value of a `KEY=value` line: with the quotes of the shell taken off.
fn unquote(value: &str) -> &str {
    let value = value.trim();
    for quote in ['"', '\''] {
        if let Some(inner) = value
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
        {
            return inner;
        }
    }
    value
}

fn os(root: &Path) -> Os {
    let content = text(&under(root, "etc/os-release"), MAX_OS_RELEASE)
        .or_else(|| text(&under(root, "usr/lib/os-release"), MAX_OS_RELEASE))
        .unwrap_or_default();
    let mut found = Os::default();
    let (mut name, mut pretty, mut version_id, mut build_id) = (None, None, None, None);
    for line in content.lines().take(MAX_LINES) {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = clean(unquote(value));
        match key {
            "PRETTY_NAME" => pretty = Some(value),
            "NAME" => name = Some(value),
            "ID" => found.id = value.to_lowercase(),
            "VERSION_ID" => version_id = Some(value),
            "BUILD_ID" => build_id = Some(value),
            _ => {}
        }
    }
    found.name = pretty.or(name).unwrap_or_default();
    found.version = version_id.or(build_id).unwrap_or_default();
    found
        .id
        .retain(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    found
}

fn cpu(root: &Path) -> Cpu {
    let content = text(&under(root, "proc/cpuinfo"), MAX_CPUINFO).unwrap_or_default();
    let mut cpu = Cpu::default();
    for line in content.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let (key, value) = (key.trim(), clean(value.trim()));
        match key {
            "processor" if cpu.threads < MAX_THREADS => cpu.threads += 1,
            "model name" | "Model name" | "Hardware" | "Model" if cpu.model.is_empty() => {
                cpu.model = value;
            }
            "vendor_id" if cpu.vendor.is_empty() => cpu.vendor = value,
            _ => {}
        }
    }
    cpu
}

/// The `mitigations=` of the command line: one word of plain characters.
fn mitigations_arg(root: &Path) -> Option<String> {
    let cmdline = text(&under(root, "proc/cmdline"), MAX_CMDLINE)?;
    let value = cmdline
        .split_whitespace()
        .rev()
        .find_map(|word| word.strip_prefix("mitigations="))?;
    let plain = value.len() <= 32
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ',' | '=' | '-'));
    plain.then(|| value.to_owned())
}

fn vulnerabilities(root: &Path) -> Vec<Vulnerability> {
    let dir = under(root, "sys/devices/system/cpu/vulnerabilities");
    let Ok(entries) = std::fs::read_dir(dir) else {
        return vec![];
    };
    let mut found: Vec<Vulnerability> = entries
        .flatten()
        .take(MAX_VULNERABILITIES * 2)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let plain = !name.is_empty()
                && name.len() <= MAX_NAME
                && name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
            let line = text(&entry.path(), MAX_FILE)?;
            let line = line.lines().next()?.trim();
            (plain && !line.is_empty()).then(|| Vulnerability {
                status: Status::of(line),
                detail: clean(line),
                name,
            })
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found.truncate(MAX_VULNERABILITIES);
    found
}

/// Everything, read now, from the files under `root` (`/` on a machine).
pub fn read(root: &Path, home: Option<&Path>) -> Info {
    Info {
        os: os(root),
        kernel: text(&under(root, "proc/sys/kernel/osrelease"), MAX_FILE)
            .map(|k| clean(k.trim()))
            .unwrap_or_default(),
        cpu: cpu(root),
        smt: text(&under(root, "sys/devices/system/cpu/smt/active"), MAX_FILE).and_then(
            |s| match s.trim() {
                "1" => Some(true),
                "0" => Some(false),
                _ => None,
            },
        ),
        mitigations_arg: mitigations_arg(root),
        vulnerabilities: vulnerabilities(root),
        packages: packages::count(root, home),
    }
}

#[cfg(test)]
mod tests;
