//! How exposed a service is, worked out from the sandboxing settings systemd holds for it, in
//! the spirit of `systemd-analyze security`. Nothing here talks to the bus.
//!
//! This is sysdeck's own scale, not `systemd-analyze`'s weights: a fixed list of checks, each
//! with a weight, and a score from 0 (everything closed) to 10 (everything open). A setting the
//! manager did not tell is left out of both sides, so it neither helps nor hurts.

use std::collections::HashMap;

mod checks;
pub mod fields;
pub mod mac;
use checks::CHECKS;

/// What a manager says about one service. Anything it did not say is `None` or absent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    pub flags: HashMap<String, bool>,
    pub texts: HashMap<String, String>,
    pub capabilities: Option<u64>,
    /// `SystemCallFilter`: whether it is an allow list, and the names.
    pub syscalls: Option<(bool, Vec<String>)>,
    /// `RestrictAddressFamilies`, the same way.
    pub families: Option<(bool, Vec<String>)>,
    pub umask: Option<u32>,
    /// `ReadWritePaths`, each without the `-` or `+` that may come first.
    pub read_write: Option<Vec<String>>,
    /// `ReadOnlyPaths`, `InaccessiblePaths` and the paths of `TemporaryFileSystem`, cleaned the
    /// same way.
    pub read_only: Option<Vec<String>>,
    pub inaccessible: Option<Vec<String>>,
    pub tmpfs: Option<Vec<String>>,
    /// `RestrictNamespaces`: the namespaces the service may make, as `CLONE_NEW*` bits.
    pub namespaces: Option<u64>,
    /// Whether the access control of the machine confines the main process of the service.
    pub confined: Option<bool>,
}

/// How the score reads, with the same cuts as `systemd-analyze`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Unsafe,
    Exposed,
    Medium,
    Ok,
    Safe,
}

impl Verdict {
    pub fn name(self) -> &'static str {
        match self {
            Verdict::Unsafe => "unsafe",
            Verdict::Exposed => "exposed",
            Verdict::Medium => "medium",
            Verdict::Ok => "ok",
            Verdict::Safe => "safe",
        }
    }
}

/// A setting a service leaves open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub name: &'static str,
    pub weight: u32,
}

/// The exposure of one service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub unit: String,
    /// Tenths, 0 to 100.
    pub exposure: u32,
    /// What is open, the heaviest first.
    pub open: Vec<Finding>,
    /// How many checks the manager gave an answer for.
    pub known: usize,
}

impl Report {
    pub fn verdict(&self) -> Verdict {
        match self.exposure {
            90.. => Verdict::Unsafe,
            70.. => Verdict::Exposed,
            40.. => Verdict::Medium,
            10.. => Verdict::Ok,
            _ => Verdict::Safe,
        }
    }

    /// The score as `7.4`.
    pub fn score(&self) -> String {
        format!("{}.{}", self.exposure / 10, self.exposure % 10)
    }
}

/// Looks at `settings`. A service about which the manager told nothing scores as fully exposed
/// only if there is nothing to count; `known` says how much the score rests on.
pub fn audit(unit: &str, settings: &Settings) -> Report {
    let (mut total, mut exposed) = (0u32, 0u32);
    let mut open = Vec::new();
    let mut known = 0usize;
    for check in &CHECKS {
        let Some(is_open) = (check.open)(settings) else {
            continue;
        };
        known = known.saturating_add(1);
        total = total.saturating_add(check.weight);
        if is_open {
            exposed = exposed.saturating_add(check.weight);
            open.push(Finding {
                name: check.name,
                weight: check.weight,
            });
        }
    }
    open.sort_by(|a, b| b.weight.cmp(&a.weight).then(a.name.cmp(b.name)));
    Report {
        unit: unit.to_owned(),
        exposure: exposed.saturating_mul(100).checked_div(total).unwrap_or(0),
        open,
        known,
    }
}

/// The reports, the most exposed first, then by name.
pub fn sort(reports: &mut [Report]) {
    reports.sort_by(|a, b| b.exposure.cmp(&a.exposure).then(a.unit.cmp(&b.unit)));
}

/// The audit of one manager: the access control of the machine and each service.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Audit {
    pub mac: mac::Mac,
    pub reports: Vec<Report>,
}

#[cfg(test)]
mod tests;
