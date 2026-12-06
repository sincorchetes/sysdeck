//! The list of things looked at, and how each says a service leaves it open.

use super::Settings;

/// Capabilities that give away the machine when kept (`capabilities(7)` numbers).
const DANGEROUS_CAPS: [u32; 5] = [16, 17, 19, 21, 22];
/// A bounding set with this many capabilities or more is "all of them".
const ALL_CAPS: u32 = 38;
const AF_PACKET: &str = "AF_PACKET";

/// Places a service must not be able to write to: the system itself.
const SYSTEM_PATHS: [&str; 5] = ["", "/usr", "/etc", "/boot", "/bin"];

pub(super) type Test = fn(&Settings) -> Option<bool>;

/// One thing looked at: its name, how much it weighs and whether the service leaves it open.
pub(super) struct Check {
    pub name: &'static str,
    pub weight: u32,
    pub open: Test,
}

fn closed_flag(settings: &Settings, name: &str) -> Option<bool> {
    settings.flags.get(name).map(|on| !on)
}

fn text_is(settings: &Settings, name: &str, open: &str) -> Option<bool> {
    settings.texts.get(name).map(|value| value == open)
}

/// Whether `list` names `path` (a trailing `/` does not matter, so `/` is the empty string).
fn names(list: &Option<Vec<String>>, path: &str) -> bool {
    list.iter()
        .flatten()
        .any(|p| p.trim_end_matches('/') == path)
}

/// Whether the system is out of the service's reach by paths instead of `ProtectSystem`: all of
/// it read-only or hidden, or `/usr` and `/etc` read-only.
fn system_covered(s: &Settings) -> bool {
    names(&s.read_only, "")
        || names(&s.inaccessible, "")
        || (names(&s.read_only, "/usr") && names(&s.read_only, "/etc"))
}

/// Whether the homes are out of reach by paths instead of `ProtectHome`.
fn home_covered(s: &Settings) -> bool {
    [&s.read_only, &s.inaccessible, &s.tmpfs]
        .iter()
        .any(|list| names(list, "/home"))
}

/// `CLONE_NEWNS` and `CLONE_NEWUSER`: the namespaces that are used to climb out of a sandbox.
const RISKY_NAMESPACES: u64 = 0x0002_0000 | 0x1000_0000;

macro_rules! flag {
    ($name:literal, $weight:literal) => {
        Check {
            name: $name,
            weight: $weight,
            open: |s| closed_flag(s, $name),
        }
    };
}

/// A group of system calls: left open if an allow list names it, or a deny list leaves it out.
/// The names are taken literally, so a group that another one contains is not followed.
macro_rules! group {
    ($group:literal) => {
        Check {
            name: concat!("SystemCallFilter ", $group),
            weight: 3,
            open: |s| {
                let (allow, names) = s.syscalls.as_ref()?;
                Some(names.iter().any(|n| n == $group) == *allow)
            },
        }
    };
}

pub(super) const CHECKS: [Check; 38] = [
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
        open: |s| text_is(s, "ProtectSystem", "no").map(|no| no && !system_covered(s)),
    },
    Check {
        name: "ProtectHome",
        weight: 10,
        open: |s| text_is(s, "ProtectHome", "no").map(|no| no && !home_covered(s)),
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
    Check {
        name: "ReadWritePaths",
        weight: 5,
        open: |s| {
            let paths = s.read_write.as_ref()?;
            Some(
                paths
                    .iter()
                    .any(|p| SYSTEM_PATHS.contains(&p.trim_end_matches('/'))),
            )
        },
    },
    Check {
        name: "MandatoryAccessControl",
        weight: 10,
        open: |s| s.confined.map(|confined| !confined),
    },
    group!("@mount"),
    group!("@swap"),
    group!("@reboot"),
    group!("@raw-io"),
    group!("@module"),
    group!("@cpu-emulation"),
    group!("@obsolete"),
    group!("@debug"),
    group!("@privileged"),
    group!("@resources"),
    group!("@clock"),
    Check {
        name: "RestrictNamespaces",
        weight: 5,
        open: |s| s.namespaces.map(|mask| mask & RISKY_NAMESPACES != 0),
    },
];
