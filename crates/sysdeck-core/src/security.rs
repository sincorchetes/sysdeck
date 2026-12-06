//! How exposed a service is, worked out from the sandboxing settings systemd holds for it, in
//! the spirit of `systemd-analyze security`. Nothing here talks to the bus.
//!
//! This is sysdeck's own scale, not `systemd-analyze`'s weights: a fixed list of checks, each
//! with a weight, and a score from 0 (everything closed) to 10 (everything open). A setting the
//! manager did not tell is left out of both sides, so it neither helps nor hurts.

use std::collections::HashMap;

/// Capabilities that give away the machine when kept (`capabilities(7)` numbers).
const DANGEROUS_CAPS: [u32; 5] = [16, 17, 19, 21, 22];
/// A bounding set with this many capabilities or more is "all of them".
const ALL_CAPS: u32 = 38;
const AF_PACKET: &str = "AF_PACKET";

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
}

type Test = fn(&Settings) -> Option<bool>;

/// One thing looked at: its name, how much it weighs and whether the service leaves it open.
struct Check {
    name: &'static str,
    weight: u32,
    open: Test,
}

fn closed_flag(settings: &Settings, name: &str) -> Option<bool> {
    settings.flags.get(name).map(|on| !on)
}

fn text_is(settings: &Settings, name: &str, open: &str) -> Option<bool> {
    settings.texts.get(name).map(|value| value == open)
}

macro_rules! flag {
    ($name:literal, $weight:literal) => {
        Check {
            name: $name,
            weight: $weight,
            open: |s| closed_flag(s, $name),
        }
    };
}

const CHECKS: [Check; 24] = [
    Check {
        name: "User",
        weight: 10,
        open: |s| {
            let root = s.texts.get("User")?.trim();
            let dynamic = s.flags.get("DynamicUser").copied().unwrap_or(false);
            Some((root.is_empty() || root == "root") && !dynamic)
        },
    },
    flag!("NoNewPrivileges", 10),
    flag!("PrivateDevices", 10),
    flag!("PrivateTmp", 10),
    flag!("ProtectKernelTunables", 10),
    flag!("ProtectKernelModules", 10),
    flag!("ProtectControlGroups", 10),
    Check {
        name: "ProtectSystem",
        weight: 10,
        open: |s| text_is(s, "ProtectSystem", "no"),
    },
    Check {
        name: "ProtectHome",
        weight: 10,
        open: |s| text_is(s, "ProtectHome", "no"),
    },
    Check {
        name: "CapabilityBoundingSet",
        weight: 10,
        open: |s| {
            let set = s.capabilities?;
            let keeps = |bit: &u32| set & (1 << bit) != 0;
            Some(set.count_ones() >= ALL_CAPS || DANGEROUS_CAPS.iter().any(keeps))
        },
    },
    Check {
        name: "SystemCallFilter",
        weight: 10,
        open: |s| s.syscalls.as_ref().map(|(_, names)| names.is_empty()),
    },
    Check {
        name: "RestrictAddressFamilies",
        weight: 8,
        open: |s| {
            let (allow, names) = s.families.as_ref()?;
            let packet = names.iter().any(|n| n.trim_start_matches('~') == AF_PACKET);
            Some(names.is_empty() || (*allow && packet) || (!*allow && !packet))
        },
    },
    flag!("PrivateNetwork", 5),
    flag!("ProtectKernelLogs", 5),
    flag!("ProtectClock", 5),
    flag!("ProtectHostname", 5),
    Check {
        name: "ProtectProc",
        weight: 5,
        open: |s| text_is(s, "ProtectProc", "default"),
    },
    Check {
        name: "ProcSubset",
        weight: 5,
        open: |s| text_is(s, "ProcSubset", "all"),
    },
    flag!("RestrictSUIDSGID", 5),
    flag!("RestrictRealtime", 5),
    flag!("LockPersonality", 5),
    flag!("MemoryDenyWriteExecute", 5),
    flag!("RemoveIPC", 3),
    Check {
        name: "UMask",
        weight: 2,
        open: |s| s.umask.map(|mask| mask & 0o022 != 0o022),
    },
];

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
    let (mut total, mut exposed) = (0, 0);
    let mut open = Vec::new();
    let mut known = 0;
    for check in &CHECKS {
        let Some(is_open) = (check.open)(settings) else {
            continue;
        };
        known += 1;
        total += check.weight;
        if is_open {
            exposed += check.weight;
            open.push(Finding {
                name: check.name,
                weight: check.weight,
            });
        }
    }
    open.sort_by(|a, b| b.weight.cmp(&a.weight).then(a.name.cmp(b.name)));
    Report {
        unit: unit.to_owned(),
        exposure: (exposed * 100).checked_div(total).unwrap_or(0),
        open,
        known,
    }
}

/// The reports, the most exposed first, then by name.
pub fn sort(reports: &mut [Report]) {
    reports.sort_by(|a, b| b.exposure.cmp(&a.exposure).then(a.unit.cmp(&b.unit)));
}

#[cfg(test)]
mod tests;
