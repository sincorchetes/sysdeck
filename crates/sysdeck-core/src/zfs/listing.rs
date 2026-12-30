//! The pools, datasets and snapshots as the runner lists them, one tab-separated line each, and
//! as the panel reads them back. What comes in is bounded and checked: a line that is not
//! what it says is left out.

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
    /// How many lines were left out: past the most of their kind, or with a name or a number
    /// that is not taken. The panel says so, so that what it shows is not taken for all there
    /// is (finding A-26 of the audit of 2026-12-29).
    pub left_out: usize,
}

/// The line that says how many were left out, which the runner writes after the others.
const LEFT_OUT: &str = "left";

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
    /// Every checked line, and the one that says how many were left out if any were.
    pub fn lines(&self) -> Vec<String> {
        let mut lines: Vec<String> = self.pools.iter().map(Pool::line).collect();
        lines.extend(self.datasets.iter().map(Dataset::line));
        lines.extend(self.snapshots.iter().map(Snapshot::line));
        if self.left_out > 0 {
            lines.push(format!("{LEFT_OUT}\t{}", self.left_out));
        }
        lines
    }
}

mod parse;

#[cfg(test)]
mod tests;
