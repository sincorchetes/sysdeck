//! The AppArmor profile of the service lets it write the files a power profile sets, by the path
//! the kernel has them at, and no other file of the processors (docs/design/security-audit.md,
//! M20). The profile is not loaded here: its rules are read and matched as AppArmor matches them.

use std::{fs, path::PathBuf};

fn profile() -> String {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../packaging/apparmor/sysdeck-powerd");
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The paths of the rules that give `w`.
fn writable(profile: &str) -> Vec<&str> {
    profile
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with('/'))
        .filter_map(|line| line.strip_suffix(',')?.rsplit_once(' '))
        .filter(|(_, access)| access.contains('w'))
        .map(|(path, _)| path.trim())
        .collect()
}

/// Whether a rule of AppArmor matches a path: `**` is any text, `*` is any text with no `/`.
fn matches(rule: &str, path: &str) -> bool {
    if let Some(rest) = rule.strip_prefix("**") {
        return (0..=path.len()).any(|at| path.is_char_boundary(at) && matches(rest, &path[at..]));
    }
    if let Some(rest) = rule.strip_prefix('*') {
        let most = path.find('/').unwrap_or(path.len());
        return (0..=most).any(|at| path.is_char_boundary(at) && matches(rest, &path[at..]));
    }
    match (rule.chars().next(), path.chars().next()) {
        (None, None) => true,
        (Some(wanted), Some(found)) if wanted == found => {
            matches(&rule[wanted.len_utf8()..], &path[found.len_utf8()..])
        }
        _ => false,
    }
}

fn may_write(profile: &str, path: &str) -> bool {
    writable(profile).iter().any(|rule| matches(rule, path))
}

#[test]
fn the_matcher_reads_the_two_wildcards_as_apparmor_does() {
    assert!(matches("/a/*/c", "/a/b/c"));
    assert!(!matches("/a/*/c", "/a/b/x/c"), "one star stays in a folder");
    assert!(matches("/a/**/c", "/a/b/x/c"));
    assert!(matches("/a/policy*/c", "/a/policy11/c"));
    assert!(!matches("/a/b", "/a/bc") && !matches("/a/bc", "/a/b"));
}

#[test]
fn what_a_power_profile_sets_may_be_written_where_the_kernel_has_it() {
    let profile = profile();
    for path in [
        // `cpu<n>/cpufreq` is a link to these.
        "/sys/devices/system/cpu/cpufreq/policy0/scaling_governor",
        "/sys/devices/system/cpu/cpufreq/policy11/scaling_governor",
        "/sys/devices/system/cpu/cpufreq/policy0/energy_performance_preference",
        "/sys/devices/system/cpu/cpufreq/boost",
        "/sys/devices/system/cpu/intel_pstate/no_turbo",
        "/sys/firmware/acpi/platform_profile",
        "/sys/devices/virtual/platform-profile/platform-profile-0/profile",
        // And as the service names them, for a kernel where they are not links.
        "/sys/devices/system/cpu/cpu3/cpufreq/scaling_governor",
        "/sys/devices/system/cpu/cpu3/cpufreq/energy_performance_preference",
    ] {
        assert!(may_write(&profile, path), "{path}");
    }
}

#[test]
fn no_other_file_of_the_processors_may_be_written() {
    let profile = profile();
    for path in [
        "/sys/devices/system/cpu/cpufreq/policy0/scaling_max_freq",
        "/sys/devices/system/cpu/cpufreq/policy0/scaling_setspeed",
        "/sys/devices/system/cpu/cpu1/online",
        "/sys/devices/system/cpu/smt/control",
        "/sys/devices/system/cpu/intel_pstate/max_perf_pct",
        "/sys/devices/system/cpu/vulnerabilities/spectre_v2",
        "/sys/kernel/mm/transparent_hugepage/enabled",
    ] {
        assert!(!may_write(&profile, path), "{path}");
    }
}
