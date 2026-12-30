//! What the panel knows about ZFS: what `sysdeck-zfsd` lists, and the disks that are free.

use sysdeck_core::zfs::{
    Request,
    listing::{Dataset, Listing, Pool, Snapshot as Taken},
};

use crate::blocks::Blocks;

/// What the tab can ask to be done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Read again, asking for the password if it is needed.
    Refresh,
    /// Mount what is not mounted: systemd restarts `zfs-mount.service` (`zfs mount -a`), as the
    /// mounts are the system's and not the runner's (`docs/design/volumes.md`, "Mounting").
    MountAll,
    Run(Request),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Snapshot {
    pub listing: Listing,
    /// The disks UDisks2 describes, to offer the free ones for a new pool.
    pub blocks: Blocks,
}

/// A line of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Pool(usize),
    Dataset(usize),
    Snapshot(usize),
}

fn pool_of(dataset: &str) -> &str {
    dataset.split('/').next().unwrap_or(dataset)
}

fn dataset_of(snapshot: &str) -> &str {
    snapshot.split('@').next().unwrap_or(snapshot)
}

impl Snapshot {
    /// Each pool, its datasets by name, and under each dataset its snapshots.
    pub fn rows(&self) -> Vec<Row> {
        let Listing {
            pools,
            datasets,
            snapshots,
            ..
        } = &self.listing;
        let mut order: Vec<usize> = (0..datasets.len()).collect();
        order.sort_by(|a, b| datasets[*a].name.cmp(&datasets[*b].name));
        let mut rows = Vec::new();
        for (p, pool) in pools.iter().enumerate() {
            rows.push(Row::Pool(p));
            for d in order
                .iter()
                .filter(|d| pool_of(&datasets[**d].name) == pool.name)
            {
                rows.push(Row::Dataset(*d));
                let under = |s: &&Taken| dataset_of(&s.name) == datasets[*d].name;
                rows.extend(
                    snapshots
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| under(s))
                        .map(|(s, _)| Row::Snapshot(s)),
                );
            }
        }
        rows
    }

    pub fn pool(&self, at: usize) -> Option<&Pool> {
        self.listing.pools.get(at)
    }

    pub fn dataset(&self, at: usize) -> Option<&Dataset> {
        self.listing.datasets.get(at)
    }

    pub fn taken(&self, at: usize) -> Option<&Taken> {
        self.listing.snapshots.get(at)
    }

    /// What a row is called, to keep the cursor on it when the list is read again.
    pub fn key(&self, row: Row) -> Option<String> {
        match row {
            Row::Pool(at) => self.pool(at).map(|p| format!("pool {}", p.name)),
            Row::Dataset(at) => self.dataset(at).map(|d| format!("dataset {}", d.name)),
            Row::Snapshot(at) => self.taken(at).map(|s| format!("snapshot {}", s.name)),
        }
    }

    /// Whether a scrub is going on, so that its progress is read sooner.
    pub fn is_scrubbing(&self) -> bool {
        self.listing
            .pools
            .iter()
            .any(|p| p.scan.contains("in progress"))
    }
}

#[cfg(test)]
pub(crate) mod tests;
