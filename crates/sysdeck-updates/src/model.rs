//! What the panel shows, in its own terms: an update with what is known about it. Every text
//! here already came cleaned and cut from `sysdeck-packagekit`.

use sysdeck_packagekit::{Info, Package, PackageId, Restart, UpdateDetail};

/// An update that is available, and what PackageKit said about it, if it said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    pub package: Package,
    pub detail: Option<UpdateDetail>,
}

impl From<Package> for Update {
    fn from(package: Package) -> Self {
        Self {
            package,
            detail: None,
        }
    }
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

    /// A security fix: PackageKit calls it so, or its detail, once read, names a CVE.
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

/// The worst restart that any of these updates is known to ask for, and whether some of them
/// have not said yet (their detail has not been read), so a worse one cannot be ruled out.
pub fn worst_restart<'a>(updates: impl IntoIterator<Item = &'a Update>) -> (Restart, bool) {
    updates
        .into_iter()
        .fold((Restart::None, false), |(worst, unknown), update| {
            (
                worst.max(update.restart()),
                unknown || update.detail.is_none(),
            )
        })
}

#[cfg(test)]
mod tests;
