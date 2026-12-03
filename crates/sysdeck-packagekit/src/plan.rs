//! What the panels make of what PackageKit said: what a simulated change would do, and how a
//! change ended.

use std::collections::HashSet;

use crate::{
    collected::Collected,
    model::{Daemon, Exit, Info, Package},
};

impl Daemon {
    /// Whether the system is declarative: its packages are decided in a configuration and not by
    /// the package manager. PackageKit says the distribution as `id;version;arch`.
    pub fn declarative(&self) -> bool {
        self.distro.split(';').next() == Some("nixos")
    }
}

/// What a simulated change would do, counted once for each package.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub updating: usize,
    pub installing: usize,
    pub downgrading: usize,
    /// What would be removed or made obsolete, by name.
    pub removing: Vec<String>,
}

impl Plan {
    pub fn of(packages: &[Package]) -> Self {
        let mut plan = Self::default();
        let mut seen = HashSet::new();
        for package in packages {
            let bucket = match package.info {
                Info::Updating => 0,
                Info::Installing | Info::Install => 1,
                Info::Downgrading | Info::Downgrade => 2,
                Info::Removing | Info::Remove | Info::Obsoleting | Info::Obsolete => 3,
                _ => continue,
            };
            if !seen.insert((bucket, package.id.clone())) {
                continue;
            }
            match bucket {
                0 => plan.updating += 1,
                1 => plan.installing += 1,
                2 => plan.downgrading += 1,
                _ => plan.removing.push(package.id.name().to_owned()),
            }
        }
        plan
    }

    pub fn is_empty(&self) -> bool {
        self.updating + self.installing + self.downgrading + self.removing.len() == 0
    }
}

/// How a change ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    pub exit: Exit,
    /// What PackageKit said went wrong, in its words.
    pub error: Option<String>,
}

impl From<Collected> for Finished {
    fn from(collected: Collected) -> Self {
        Self {
            exit: collected.exit,
            error: collected.error.map(|(_, words)| words),
        }
    }
}

#[cfg(test)]
mod tests;
