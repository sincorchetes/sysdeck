//! How long a boot took and why, worked out from the timestamps systemd keeps, the way
//! `systemd-analyze` does it. Nothing here talks to the bus.
//!
//! Every moment is in microseconds of the monotonic clock; zero means it never happened.

use std::collections::{HashMap, HashSet};

/// The longest critical chain followed.
const MAX_CHAIN: usize = 64;

/// The moments of the manager itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BootStamps {
    /// How long before the kernel started the firmware and the boot loader did.
    pub firmware: u64,
    pub loader: u64,
    pub initrd: u64,
    pub userspace: u64,
    pub finish: u64,
}

/// A stage of the boot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Firmware,
    Loader,
    Kernel,
    Initrd,
    Userspace,
}

impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Phase::Firmware => "firmware",
            Phase::Loader => "loader",
            Phase::Kernel => "kernel",
            Phase::Initrd => "initrd",
            Phase::Userspace => "userspace",
        }
    }
}

/// The stages and how long each took. The user's manager has only its own. Empty until the
/// boot has finished.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Summary {
    pub phases: Vec<(Phase, u64)>,
    pub total: u64,
}

pub fn summary(stamps: &BootStamps, user: bool) -> Option<Summary> {
    if stamps.finish == 0 || stamps.finish < stamps.userspace {
        return None;
    }
    let userspace = stamps.finish.saturating_sub(stamps.userspace);
    if user {
        return Some(Summary {
            phases: vec![(Phase::Userspace, userspace)],
            total: userspace,
        });
    }
    let kernel_ended = if stamps.initrd > 0 {
        stamps.initrd
    } else {
        stamps.userspace
    };
    let initrd = if stamps.initrd > 0 {
        stamps.userspace.saturating_sub(stamps.initrd)
    } else {
        0
    };
    let all = [
        (
            Phase::Firmware,
            stamps.firmware.saturating_sub(stamps.loader),
        ),
        (Phase::Loader, stamps.loader),
        (Phase::Kernel, kernel_ended),
        (Phase::Initrd, initrd),
        (Phase::Userspace, userspace),
    ];
    Some(Summary {
        phases: all.into_iter().filter(|(_, took)| *took > 0).collect(),
        total: stamps
            .firmware
            .max(stamps.loader)
            .saturating_add(stamps.finish),
    })
}

/// When a unit started to come up and when it was up, and what it is ordered after.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UnitTimes {
    pub name: String,
    pub activating: u64,
    pub activated: u64,
    /// For a unit that does its job and ends, when it ended.
    pub deactivated: u64,
    pub after: Vec<String>,
}

impl UnitTimes {
    /// How long it took to come up (or, for one that never stays up, to do its job).
    pub fn took(&self) -> u64 {
        if self.activating == 0 {
            0
        } else if self.activated >= self.activating {
            self.activated.saturating_sub(self.activating)
        } else {
            self.deactivated.saturating_sub(self.activating)
        }
    }
}

/// The units that took time to start, the slowest first.
pub fn blame(units: &[UnitTimes]) -> Vec<(String, u64)> {
    let mut slow: Vec<(String, u64)> = units
        .iter()
        .filter(|u| u.took() > 0)
        .map(|u| (u.name.clone(), u.took()))
        .collect();
    slow.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    slow
}

/// A step of the critical chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub name: String,
    /// Since userspace started: when it began, or when it was reached if it took no time.
    pub at: u64,
    pub took: u64,
}

/// From `target`, each time the unit it was ordered after that was up last: what held it up.
pub fn critical_chain(units: &[UnitTimes], stamps: &BootStamps, target: &str) -> Vec<Link> {
    let by_name: HashMap<&str, &UnitTimes> = units.iter().map(|u| (u.name.as_str(), u)).collect();
    let mut chain = Vec::new();
    let mut seen = HashSet::new();
    let mut next = by_name.get(target).copied();
    while let Some(unit) = next.filter(|u| seen.insert(u.name.as_str())) {
        let took = unit.took();
        let moment = if took > 0 {
            unit.activating
        } else {
            unit.activated
        };
        chain.push(Link {
            name: unit.name.clone(),
            at: moment.saturating_sub(stamps.userspace),
            took,
        });
        if chain.len() == MAX_CHAIN {
            break;
        }
        next = unit
            .after
            .iter()
            .filter_map(|name| by_name.get(name.as_str()).copied())
            .filter(|u| u.activated > 0 && u.activated <= stamps.finish)
            .filter(|u| !seen.contains(u.name.as_str()))
            .max_by(|a, b| {
                a.activated
                    .cmp(&b.activated)
                    .then_with(|| b.name.cmp(&a.name))
            });
    }
    chain
}

#[cfg(test)]
mod tests;
