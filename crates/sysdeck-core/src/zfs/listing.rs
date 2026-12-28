//! The pools, datasets and snapshots as the runner lists them, one tab-separated line each, and
//! as the panel reads them back. What comes in is bounded and checked: a line that is not
//! what it says is left out.

use super::{
    MAX_ENTRIES, MAX_POOLS,
    names::{is_dataset, is_guid, is_pool, is_snapshot},
};

const MAX_TEXT: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pool {
    pub name: String,
    pub health: String,
    pub size: u64,
    pub allocated: u64,
    pub guid: String,
    /// What the last scrub says, in a line.
    pub scan: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dataset {
    pub name: String,
    pub used: u64,
    pub available: u64,
    pub mountpoint: String,
    pub guid: String,
    /// What ZFS says of it: `off`, or the algorithm.
    pub encryption: String,
    /// `available` once its key is loaded, `unavailable` while it is locked, `-` if it has none.
    pub keystatus: String,
    /// Whether it is mounted now (`mounted=yes`): a mountpoint says only where it would be.
    pub mounted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub name: String,
    pub used: u64,
    pub guid: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
    pub pools: Vec<Pool>,
    pub datasets: Vec<Dataset>,
    pub snapshots: Vec<Snapshot>,
}

fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_TEXT)
        .collect()
}

impl Pool {
    pub fn line(&self) -> String {
        let Self {
            name,
            health,
            size,
            allocated,
            guid,
            scan,
        } = self;
        format!(
            "pool\t{name}\t{health}\t{size}\t{allocated}\t{guid}\t{}",
            clean(scan)
        )
    }
}

impl Dataset {
    pub fn line(&self) -> String {
        let Self {
            name,
            used,
            available,
            mountpoint,
            guid,
            encryption,
            keystatus,
            mounted,
        } = self;
        format!(
            "dataset\t{name}\t{used}\t{available}\t{}\t{guid}\t{}\t{}\t{}",
            clean(mountpoint),
            clean(encryption),
            clean(keystatus),
            if *mounted { "yes" } else { "no" }
        )
    }

    pub fn is_encrypted(&self) -> bool {
        !matches!(self.encryption.as_str(), "" | "off" | "-")
    }

    /// Encrypted, and its key is not loaded: what is in it cannot be read.
    pub fn is_locked(&self) -> bool {
        self.is_encrypted() && self.keystatus == "unavailable"
    }
}

impl Snapshot {
    pub fn line(&self) -> String {
        format!("snapshot\t{}\t{}\t{}", self.name, self.used, self.guid)
    }
}

impl Listing {
    pub fn parse<S: AsRef<str>>(lines: &[S]) -> Self {
        let mut listing = Self::default();
        for line in lines {
            let fields: Vec<&str> = line.as_ref().split('\t').collect();
            let entries = listing
                .datasets
                .len()
                .saturating_add(listing.snapshots.len());
            match fields.as_slice() {
                ["pool", name, health, size, allocated, guid, scan]
                    if listing.pools.len() < MAX_POOLS =>
                {
                    if let (true, true, Ok(size), Ok(allocated)) = (
                        is_pool(name),
                        is_guid(guid),
                        size.parse(),
                        allocated.parse(),
                    ) {
                        let (health, scan) = (clean(health), clean(scan));
                        listing.pools.push(Pool {
                            name: (*name).to_owned(),
                            health,
                            size,
                            allocated,
                            guid: (*guid).to_owned(),
                            scan,
                        });
                    }
                }
                [
                    "dataset",
                    name,
                    used,
                    available,
                    mountpoint,
                    guid,
                    encryption,
                    keystatus,
                    mounted,
                ] if entries < MAX_ENTRIES => {
                    if let (true, true, Ok(used), Ok(available)) = (
                        is_dataset(name),
                        is_guid(guid),
                        used.parse(),
                        available.parse(),
                    ) {
                        let mountpoint = clean(mountpoint);
                        listing.datasets.push(Dataset {
                            name: (*name).to_owned(),
                            used,
                            available,
                            mountpoint,
                            guid: (*guid).to_owned(),
                            encryption: clean(encryption),
                            keystatus: clean(keystatus),
                            mounted: *mounted == "yes",
                        });
                    }
                }
                ["snapshot", name, used, guid] if entries < MAX_ENTRIES => {
                    if let (true, true, Ok(used)) = (is_snapshot(name), is_guid(guid), used.parse())
                    {
                        listing.snapshots.push(Snapshot {
                            name: (*name).to_owned(),
                            used,
                            guid: (*guid).to_owned(),
                        });
                    }
                }
                _ => {}
            }
        }
        listing
    }
}

#[cfg(test)]
mod tests;
