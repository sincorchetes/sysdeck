//! The profile of AppArmor of the class that mounts the snapshots of LVM allows one kind of mount,
//! and it is the kind that the class asks for (L1 of `docs/design/security-audit.md`).

use std::{fs, path::Path};

use sysdeck_backup_snap::{FsKind, mount_options};

fn mount_rules() -> Vec<String> {
    let profile =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/apparmor/sysdeck-backup-run");
    fs::read_to_string(profile)
        .unwrap()
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("mount "))
        .map(str::to_owned)
        .collect()
}

/// The options of the one rule, as the profile writes them.
fn allowed() -> Vec<String> {
    let rules = mount_rules();
    let [rule] = rules.as_slice() else {
        panic!(
            "the profile has one rule of mount, not {}: {rules:?}",
            rules.len()
        );
    };
    let (_, rest) = rule
        .split_once("options=(")
        .expect("the rule names its options");
    let (options, _) = rest.split_once(')').unwrap();
    options
        .split(',')
        .map(|option| option.trim().to_owned())
        .collect()
}

#[test]
fn the_profile_allows_only_a_mount_that_cannot_be_written_or_run() {
    assert_eq!(allowed(), ["ro", "nosuid", "nodev", "noexec"]);
}

#[test]
fn what_the_class_asks_for_has_every_option_the_profile_wants() {
    for fs in [FsKind::Ext4, FsKind::Xfs] {
        let asked: Vec<&str> = mount_options(fs).split(',').collect();
        for option in allowed() {
            assert!(
                asked.contains(&option.as_str()),
                "{fs:?} is mounted without {option}"
            );
        }
    }
}
