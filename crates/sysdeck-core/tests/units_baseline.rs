//! The hardening that every system unit of sysdeck has, checked line by line: a unit that is
//! added without one of them, or loses one, is named with the line it lacks. The score of
//! `nix/tests/units-security.nix` covers the same units as a whole, and a line of little weight
//! can go without moving it; this test does not let it. What a unit does not have on purpose is
//! in `EXCEPTIONS`, with the reason, and an exception that is no longer needed fails too.

#![allow(clippy::expect_used)]

use std::{fs, path::Path};

use sysdeck_testutil::units::{settings, values_of};

/// Lines that every unit has, with this value.
const EVERY: [(&str, &str); 9] = [
    ("NoNewPrivileges", "true"),
    ("SystemCallArchitectures", "native"),
    ("LockPersonality", "true"),
    ("RestrictRealtime", "true"),
    ("RestrictSUIDSGID", "true"),
    ("MemoryDenyWriteExecute", "true"),
    ("ProtectClock", "true"),
    ("ProtectHostname", "true"),
    ("UMask", "0077"),
];

/// Lines that every unit says, whatever it gives in them.
const SAID: [&str; 2] = ["CapabilityBoundingSet", "RestrictAddressFamilies"];

/// What a unit does not have on purpose: the unit, the line, and why.
const EXCEPTIONS: [(&str, &str, &str); 1] = [(
    "sysdeck-repod.service.in",
    "UMask",
    "apt and dnf read the files of the repositories it writes as other users (0022)",
)];

fn units() -> Vec<(String, String)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/systemd");
    let mut found: Vec<(String, String)> = fs::read_dir(folder)
        .expect("the folder of the units")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.to_string_lossy().ends_with(".service.in"))
        .map(|path| {
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            (name, fs::read_to_string(&path).expect("a unit"))
        })
        .collect();
    found.sort();
    found
}

fn excused(unit: &str, line: &str) -> bool {
    EXCEPTIONS.iter().any(|(u, l, _)| *u == unit && *l == line)
}

/// What `unit` lacks of the baseline, as the names of the lines.
fn lacks(text: &str) -> Vec<String> {
    let read = settings(text);
    let has = |key: &str, value: &str| values_of(&read, key).contains(&value);
    let mut missing: Vec<String> = EVERY
        .iter()
        .filter(|(key, value)| !has(key, value))
        .map(|(key, _)| (*key).to_owned())
        .collect();
    missing.extend(
        SAID.iter()
            .filter(|key| values_of(&read, key).is_empty())
            .map(|key| (*key).to_owned()),
    );
    // The set of a service first, and what a unit adds to it after (`@system-service @mount`).
    let filtered = values_of(&read, "SystemCallFilter")
        .iter()
        .any(|value| value.split_whitespace().next() == Some("@system-service"));
    if !filtered {
        missing.push("SystemCallFilter".to_owned());
    }
    if !has("PrivateNetwork", "true") && !has("IPAddressDeny", "any") {
        missing.push("PrivateNetwork".to_owned());
    }
    // A unit with no user of its own runs as root, as one that says so.
    let root = values_of(&read, "User").is_empty_or_root() && !has("DynamicUser", "yes");
    if root && !has("LimitCORE", "0") {
        missing.push("LimitCORE".to_owned());
    }
    missing
}

trait RootUser {
    fn is_empty_or_root(&self) -> bool;
}

impl RootUser for Vec<&str> {
    fn is_empty_or_root(&self) -> bool {
        self.is_empty() || self.contains(&"root")
    }
}

#[test]
fn every_system_unit_has_the_hardening_of_all_of_them() {
    let units = units();
    // If the folder moved, the test must not pass for having read nothing.
    assert!(units.len() >= 30, "only {} units", units.len());
    let short: Vec<String> = units
        .iter()
        .flat_map(|(name, text)| {
            lacks(text)
                .into_iter()
                .filter(|line| !excused(name, line))
                .map(move |line| format!("{name}: {line}"))
        })
        .collect();
    assert!(short.is_empty(), "{short:#?}");
}

/// The services of the bus (`SERVICES` of the Makefile) answer a call that the filter refuses with
/// `EPERM` (decided 2026-12-30): the caller gets an error and the journal the errno, where a
/// `SIGSYS` would end the service in the middle of a request and the caller would see the bus go.
#[test]
fn a_call_the_filter_refuses_fails_with_eperm_in_every_service_of_the_bus() {
    let makefile =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/Makefile"))
            .expect("the Makefile");
    let mut lines = makefile
        .lines()
        .skip_while(|line| !line.starts_with("SERVICES ="));
    lines.next().expect("SERVICES in the Makefile");
    let mut services = Vec::new();
    for line in lines {
        services.push(format!(
            "{}.service.in",
            line.trim().split(':').next().expect("a unit")
        ));
        if !line.ends_with('\\') {
            break;
        }
    }
    assert_eq!(services.len(), 15, "{services:?}");
    let units = units();
    for service in services {
        let (_, text) = units
            .iter()
            .find(|(name, _)| *name == service)
            .unwrap_or_else(|| panic!("{service} is not in packaging/systemd"));
        let read = settings(text);
        assert_eq!(
            values_of(&read, "SystemCallErrorNumber"),
            ["EPERM"],
            "{service}"
        );
    }
}

#[test]
fn every_exception_is_still_needed() {
    let units = units();
    for (unit, line, why) in EXCEPTIONS {
        let (_, text) = units
            .iter()
            .find(|(name, _)| name == unit)
            .unwrap_or_else(|| panic!("{unit} is gone: {why}"));
        assert!(
            lacks(text).iter().any(|l| l == line),
            "{unit} has {line} now"
        );
    }
}

#[test]
fn a_unit_without_a_line_is_said_to_lack_it() {
    let full = "[Service]\nNoNewPrivileges=true\nSystemCallArchitectures=native\nLockPersonality=true\n\
        RestrictRealtime=true\nRestrictSUIDSGID=true\nMemoryDenyWriteExecute=true\nProtectClock=true\n\
        ProtectHostname=true\nUMask=0077\nCapabilityBoundingSet=\nRestrictAddressFamilies=AF_UNIX\n\
        SystemCallFilter=@system-service\nPrivateNetwork=true\nUser=sysdeck-x\n";
    assert!(lacks(full).is_empty(), "{:?}", lacks(full));
    assert_eq!(lacks(&full.replace("UMask=0077", "UMask=0022")), ["UMask"]);
    assert_eq!(
        lacks(&full.replace("PrivateNetwork=true", "")),
        ["PrivateNetwork"]
    );
    assert_eq!(
        lacks(&full.replace(
            "SystemCallFilter=@system-service",
            "SystemCallFilter=~@mount"
        )),
        ["SystemCallFilter"]
    );
    assert!(
        lacks(&full.replace("@system-service", "@system-service @mount")).is_empty(),
        "what a unit adds to the set"
    );
    assert_eq!(
        lacks(&full.replace("User=sysdeck-x", "User=root")),
        ["LimitCORE"]
    );
    assert_eq!(
        lacks(&full.replace("User=sysdeck-x", "")),
        ["LimitCORE"],
        "root, unsaid"
    );
    assert!(lacks(&full.replace("User=sysdeck-x", "DynamicUser=yes")).is_empty());
    assert_eq!(
        lacks(&full.replace("CapabilityBoundingSet=\n", "")),
        ["CapabilityBoundingSet"]
    );
}
