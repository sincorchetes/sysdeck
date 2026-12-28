//! The profile of AppArmor of the class that mounts Btrfs allows the two mounts that the class asks
//! for and no other (what L1 of `docs/design/security-audit.md` left for this profile).

use std::{fs, path::Path};

use sysdeck_backup_btrfs::{MOUNT_OPTIONS, TOP_OPTIONS};

/// The options of each rule of `mount` of the profile, as it writes them.
fn allowed() -> Vec<Vec<String>> {
    let profile = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../packaging/apparmor/sysdeck-backup-run-btrfs");
    fs::read_to_string(profile)
        .unwrap()
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("mount "))
        .map(|rule| {
            assert!(rule.starts_with("mount fstype=btrfs options=("), "{rule}");
            assert!(rule.ends_with("-> /run/sysdeck-backup-mnt/*/,"), "{rule}");
            let (_, rest) = rule.split_once("options=(").unwrap();
            let (options, _) = rest.split_once(')').unwrap();
            options.split(',').map(|o| o.trim().to_owned()).collect()
        })
        .collect()
}

/// What `mount` is asked for, as AppArmor sees it: the flags, with `rw` where there is no `ro`,
/// and not what only the file system reads (`subvolid`).
fn flags(asked: &str) -> Vec<String> {
    let mut flags: Vec<String> = asked
        .split(',')
        .filter(|option| !option.starts_with("subvolid="))
        .map(str::to_owned)
        .collect();
    if !flags.iter().any(|flag| flag == "ro") {
        flags.insert(0, "rw".to_owned());
    }
    flags
}

#[test]
fn the_profile_allows_the_two_mounts_of_the_class_and_no_other() {
    let snapshot = format!("{MOUNT_OPTIONS},subvolid=256");
    assert_eq!(allowed(), [flags(TOP_OPTIONS), flags(&snapshot)]);
}

#[test]
fn nothing_that_is_mounted_runs_is_a_device_or_raises_a_user() {
    for rule in allowed() {
        for must in ["nosuid", "nodev", "noexec"] {
            assert!(
                rule.iter().any(|option| option == must),
                "{rule:?} lacks {must}"
            );
        }
    }
}
