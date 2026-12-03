//! The names of the network interfaces, by the number `systemd-resolved` uses for them.
//!
//! `systemd-resolved` says which interface a server belongs to by its number, and says nothing of
//! its name, so the names are read from `/sys/class/net/*/ifindex` (read-only, unprivileged, no
//! process spawned, at most 512 interfaces and a few bytes of each file).

use std::{fs::File, io::Read, path::Path};

const MOST: usize = 512;
const MAX_FILE: u64 = 16;

/// The interfaces under `root` (`/` on a machine): number and name, by number.
pub fn names(root: &Path) -> Vec<(u32, String)> {
    let Ok(entries) = std::fs::read_dir(root.join("sys/class/net")) else {
        return vec![];
    };
    let mut found: Vec<(u32, String)> = entries
        .flatten()
        .take(MOST)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let plain = !name.is_empty()
                && name.len() <= 15
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'));
            let mut text = String::new();
            File::open(entry.path().join("ifindex"))
                .ok()?
                .take(MAX_FILE)
                .read_to_string(&mut text)
                .ok()?;
            plain.then(|| Some((text.trim().parse().ok()?, name)))?
        })
        .collect();
    found.sort();
    found
}

#[cfg(test)]
mod tests;
