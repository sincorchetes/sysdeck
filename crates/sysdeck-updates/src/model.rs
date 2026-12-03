//! What the panel shows, in its own terms: an update with what is known about it, and what a
//! simulated change would do. Every text here already came cleaned and cut from
//! `sysdeck-packagekit`.

use std::collections::HashSet;

use sysdeck_packagekit::{Daemon, Info, Package, PackageId, Restart, UpdateDetail};

/// An update that is available, and what PackageKit said about it, if it said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    pub package: Package,
    pub detail: Option<UpdateDetail>,
}

impl Update {
    pub fn id(&self) -> &PackageId {
        &self.package.id
    }

    /// How much it matters: higher is more urgent.
    pub fn urgency(&self) -> u8 {
        self.package.info.urgency()
    }

    /// What using it asks for afterwards.
    pub fn restart(&self) -> Restart {
        self.detail.as_ref().map(|d| d.restart).unwrap_or_default()
    }

    /// A security fix: PackageKit calls it so, or it names a CVE.
    pub fn is_security(&self) -> bool {
        self.urgency() >= Info::Security.urgency()
            || self.detail.as_ref().is_some_and(|d| !d.cves.is_empty())
    }
}

/// The most urgent first, and by name among those that matter the same.
pub fn sort(updates: &mut [Update]) {
    updates.sort_by(|a, b| {
        b.urgency()
            .cmp(&a.urgency())
            .then_with(|| a.id().name().cmp(b.id().name()))
    });
}

/// The worst restart that any of these updates asks for.
pub fn worst_restart<'a>(updates: impl IntoIterator<Item = &'a Update>) -> Restart {
    updates
        .into_iter()
        .map(Update::restart)
        .max()
        .unwrap_or_default()
}

/// Whether the system is declarative: its updates are decided in a configuration and not by
/// the package manager. PackageKit says the distribution as `id;version;arch`.
pub fn declarative(daemon: &Daemon) -> bool {
    daemon.distro.split(';').next() == Some("nixos")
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

#[cfg(test)]
mod tests;
