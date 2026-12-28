//! The service of ZFS, its classes and the two classes of ZFS of the backups have a profile of
//! AppArmor and a domain of SELinux of their own, and the package installs, loads and removes
//! them (M11 of `docs/design/security-audit.md`).

use std::{fs, path::Path};

const PROFILES: [&str; 3] = ["zfsd", "zfs-run", "backup-run-zfs"];

fn packaging(file: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../packaging")
        .join(file);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The lines of a policy that are rules, and not what is said about them.
fn rules(policy: &str) -> Vec<&str> {
    policy
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect()
}

#[test]
fn each_program_has_a_profile_that_is_attached_to_it() {
    for name in PROFILES {
        let profile = packaging(&format!("apparmor/sysdeck-{name}"));
        let attached = format!("profile sysdeck-{name} @LIBEXEC@/sysdeck-{name} ");
        assert!(profile.contains(&attached), "{name}: {attached}");
        let own = format!("include if exists <local/sysdeck-{name}>");
        assert!(
            profile.contains(&own),
            "{name}: the administrator has a file"
        );
    }
}

#[test]
fn the_package_installs_loads_and_removes_the_three_profiles() {
    for list in ["Makefile", "deb/postinst", "deb/prerm"] {
        let text = packaging(list).replace("\\\n", " ");
        let words: Vec<&str> = text.split_whitespace().collect();
        for name in PROFILES {
            let named = words.iter().any(|word| word.trim_end_matches(';') == name);
            assert!(named, "{list} does not name {name}");
        }
    }
}

#[test]
fn only_the_programs_that_run_zfs_hold_a_capability_and_it_is_one() {
    let service = packaging("apparmor/sysdeck-zfsd");
    assert!(
        !rules(&service)
            .iter()
            .any(|rule| rule.starts_with("capability")),
        "the service on the bus holds none"
    );
    for name in ["zfs-run", "backup-run-zfs"] {
        let profile = packaging(&format!("apparmor/sysdeck-{name}"));
        let held: Vec<&str> = rules(&profile)
            .into_iter()
            .filter(|rule| rule.starts_with("capability"))
            .collect();
        assert_eq!(held, ["capability sys_admin,"], "{name}");
    }
}

#[test]
fn the_backups_mount_only_zfs_read_only_in_the_folder_of_the_mounts() {
    let profile = packaging("apparmor/sysdeck-backup-run-zfs");
    let mounts: Vec<&str> = rules(&profile)
        .into_iter()
        .filter(|rule| rule.starts_with("mount "))
        .collect();
    assert!(!mounts.is_empty());
    for rule in mounts {
        assert!(
            rule.starts_with("mount fstype=zfs options=(ro, nosuid, nodev, noexec"),
            "{rule}"
        );
        assert!(rule.ends_with("-> /run/sysdeck-backup-mnt/*/,"), "{rule}");
    }
    let service = packaging("apparmor/sysdeck-zfs-run");
    assert!(
        !rules(&service).iter().any(|rule| rule.starts_with("mount")),
        "the classes of the service mount nothing"
    );
}

#[test]
fn each_program_has_a_domain_and_its_file_is_labeled_where_each_distribution_puts_it() {
    let contexts = [
        ("selinux/sysdeck.fc", "sysdeck-zfsd", "sysdeck_zfsd_exec_t"),
        (
            "selinux/sysdeck.fc",
            "sysdeck-zfs-run",
            "sysdeck_zfs_run_exec_t",
        ),
        (
            "selinux/sysdeck_backups.fc",
            "sysdeck-backup-run-zfs",
            "sysdeck_backup_zfs_exec_t",
        ),
    ];
    for (file, program, kind) in contexts {
        let labels = packaging(file);
        for folder in ["/usr/libexec/sysdeck", "/usr/lib/sysdeck"] {
            let line = format!("{folder}/{program}\t--\tgen_context(system_u:object_r:{kind},s0)");
            assert!(labels.lines().any(|l| l == line), "{file}: {line}");
        }
    }
    let service = packaging("selinux/sysdeck.te");
    assert!(service.contains("sysdeck_daemon_template(zfsd)"));
    assert!(service.contains("init_daemon_domain(sysdeck_zfs_run_t, sysdeck_zfs_run_exec_t)"));
    let backups = packaging("selinux/sysdeck_backups.te");
    assert!(backups.contains("sysdeck_backup_domain_template(zfs)"));
}

#[test]
fn nothing_of_zfs_is_reached_in_the_domain_of_what_is_not_confined() {
    let backups = packaging("selinux/sysdeck_backups.te");
    assert!(
        !rules(&backups)
            .iter()
            .any(|rule| rule.contains("unconfined_service_t")),
        "the driver of the backups reaches its classes in their own domains"
    );
    let reach = "allow sysdeck_backup_cycle_t sysdeck_backup_zfs_t:unix_stream_socket connectto;";
    assert!(rules(&backups).contains(&reach), "{reach}");
    let service = packaging("selinux/sysdeck.te");
    let reach = "allow sysdeck_zfsd_t sysdeck_zfs_run_t:unix_stream_socket connectto;";
    assert!(rules(&service).contains(&reach), "{reach}");
}
