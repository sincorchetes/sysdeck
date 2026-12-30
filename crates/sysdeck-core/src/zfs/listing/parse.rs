//! Reading the lines of a listing back: each kind up to its most, and a count of what was left.

use super::{Dataset, LEFT_OUT, Listing, Pool, Snapshot, clean};
use crate::zfs::{
    MAX_ENTRIES, MAX_POOLS,
    names::{is_dataset, is_guid, is_pool, is_snapshot},
};

impl Listing {
    /// What the lines say. A line past the most of its kind, or that is not what it says, is
    /// left out and counted; datasets and snapshots each have their own most, so that many
    /// datasets leave room for their snapshots.
    pub fn parse<S: AsRef<str>>(lines: &[S]) -> Self {
        let mut listing = Self::default();
        for line in lines {
            let fields: Vec<&str> = line.as_ref().split('\t').collect();
            if let [LEFT_OUT, count] = fields.as_slice() {
                // What the runner left out before these lines reached here.
                let count = count.parse().unwrap_or(1);
                listing.left_out = listing.left_out.saturating_add(count);
            } else if !listing.take(&fields) {
                listing.left_out = listing.left_out.saturating_add(1);
            }
        }
        listing
    }

    /// Takes one line; `false` if it is left out.
    fn take(&mut self, fields: &[&str]) -> bool {
        match fields {
            ["pool", name, health, size, allocated, guid, scan] if self.pools.len() < MAX_POOLS => {
                let (true, true, Ok(size), Ok(allocated)) = (
                    is_pool(name),
                    is_guid(guid),
                    size.parse(),
                    allocated.parse(),
                ) else {
                    return false;
                };
                self.pools.push(Pool {
                    name: (*name).to_owned(),
                    health: clean(health),
                    size,
                    allocated,
                    guid: (*guid).to_owned(),
                    scan: clean(scan),
                });
                true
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
            ] if self.datasets.len() < MAX_ENTRIES => {
                let (true, true, Ok(used), Ok(available)) = (
                    is_dataset(name),
                    is_guid(guid),
                    used.parse(),
                    available.parse(),
                ) else {
                    return false;
                };
                self.datasets.push(Dataset {
                    name: (*name).to_owned(),
                    used,
                    available,
                    mountpoint: clean(mountpoint),
                    guid: (*guid).to_owned(),
                    encryption: clean(encryption),
                    keystatus: clean(keystatus),
                    mounted: *mounted == "yes",
                });
                true
            }
            ["snapshot", name, used, guid] if self.snapshots.len() < MAX_ENTRIES => {
                let (true, true, Ok(used)) = (is_snapshot(name), is_guid(guid), used.parse())
                else {
                    return false;
                };
                self.snapshots.push(Snapshot {
                    name: (*name).to_owned(),
                    used,
                    guid: (*guid).to_owned(),
                });
                true
            }
            _ => false,
        }
    }
}
