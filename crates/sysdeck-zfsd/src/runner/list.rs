//! The pools, datasets and snapshots, read from `zpool` and `zfs` and written as the listing
//! the panel reads. What they print is untrusted: `Listing::parse` checks and bounds it.

use std::collections::HashMap;

use sysdeck_core::zfs::{Program, listing::Listing};

use super::{Zfs, run};

/// The line of `scan:` of each pool in `zpool status`.
fn scans(status: &str) -> HashMap<String, String> {
    let mut found = HashMap::new();
    let mut pool = None;
    for line in status.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix("pool:") {
            pool = Some(name.trim().to_owned());
        } else if let (Some(scan), Some(pool)) = (line.strip_prefix("scan:"), &pool) {
            found.insert(pool.clone(), scan.trim().to_owned());
        }
    }
    found
}

fn lines(kind: &str, output: &str, extra: impl Fn(&str) -> String) -> Vec<String> {
    output
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| format!("{kind}\t{line}{}", extra(line)))
        .collect()
}

pub fn listing(zfs: &impl Zfs) -> Result<Vec<String>, String> {
    let pools = run(
        zfs,
        Program::Zpool,
        &["list", "-Hp", "-o", "name,health,size,allocated,guid"],
    )?;
    let status = run(zfs, Program::Zpool, &["status", "-p"]).unwrap_or_default();
    let scans = scans(&status);
    let datasets = run(
        zfs,
        Program::Zfs,
        &[
            "list",
            "-Hp",
            "-t",
            "filesystem",
            "-o",
            "name,used,available,mountpoint,guid,encryption,keystatus,mounted",
        ],
    )?;
    let snapshots = run(
        zfs,
        Program::Zfs,
        &["list", "-Hp", "-t", "snapshot", "-o", "name,used,guid"],
    )?;
    let mut all = lines("pool", &pools, |line| {
        let name = line.split('\t').next().unwrap_or_default();
        format!("\t{}", scans.get(name).map_or("", String::as_str))
    });
    all.extend(lines("dataset", &datasets, |_| String::new()));
    all.extend(lines("snapshot", &snapshots, |_| String::new()));
    // Written again from what was understood, so only checked lines go on.
    let parsed = Listing::parse(&all);
    let mut checked: Vec<String> = parsed.pools.iter().map(|p| p.line()).collect();
    checked.extend(parsed.datasets.iter().map(|d| d.line()));
    checked.extend(parsed.snapshots.iter().map(|s| s.line()));
    Ok(checked)
}
