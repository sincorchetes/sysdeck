//! The package and the tool say the same: what is installed at install gives no service a file of
//! the system, each grant has exactly its rules, and they are installed where `systemd-tmpfiles`
//! does not read (`docs/design/security-audit.md`, M13).

#![allow(clippy::unwrap_used)]

mod common;

use std::fs;

use common::{GROUPS, packaged};
use sysdeck_grant::rules::{self, Kind};
use sysdeck_grant::{Grant, Layout};

const BASE: &str = include_str!("../../../packaging/tmpfiles.conf");
const MAKEFILE: &str = include_str!("../../../packaging/Makefile");
const SYSUSERS: &str = include_str!("../../../packaging/sysusers.conf");

/// The lines of a file of tmpfiles that are rules, with their spaces made one.
fn lines(text: &str) -> Vec<String> {
    text.lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect()
}

#[test]
fn what_is_installed_at_install_gives_no_service_a_file_of_the_system() {
    let base = lines(BASE);
    assert!(!base.is_empty());
    for group in GROUPS {
        assert!(
            base.iter().all(|line| !line.contains(group)),
            "{group} is given something at install"
        );
    }
    for place in [
        "/etc/group",
        "/etc/gshadow",
        "/etc/yum.repos.d",
        "/etc/pki",
        "/etc/apt",
        "/etc/netplan",
        "/sys/fs/selinux",
    ] {
        assert!(
            base.iter().all(|line| !line.contains(place)),
            "{place} is touched at install"
        );
    }
    // The two files that two units name are made, and for root alone: no owner, group or mode
    // is set, so a file that is there (an older package gave it to the service) is left alone.
    let made: Vec<_> = base
        .iter()
        .filter(|line| line.contains("/etc/sysctl.d") || line.contains("logind.conf.d"))
        .collect();
    assert_eq!(
        made,
        [
            "f /etc/sysctl.d/90-sysdeck.conf - - - -",
            "d /etc/systemd/logind.conf.d 0755 root root -",
            "f /etc/systemd/logind.conf.d/90-sysdeck.conf - - - -",
        ]
    );
    // Nothing else of /etc but the folders of LVM, and nothing there is for a group to write.
    for line in &base {
        let fields: Vec<_> = line.split(' ').collect();
        let (path, mode) = (fields[1], fields[2]);
        if path.starts_with("/etc/") && !made.contains(&line) {
            assert!(path.starts_with("/etc/lvm/"), "{line}");
        }
        if mode != "-" {
            let mode = u32::from_str_radix(mode, 8).unwrap();
            let roots = fields[4] == "root" || fields[4] == "-";
            assert!(mode & 0o002 == 0, "{line}");
            assert!(roots || !path.starts_with("/etc/"), "{line}");
        }
    }
}

#[test]
fn each_grant_has_exactly_its_rules() {
    let expected: [(Grant, &[&str]); 9] = [
        (
            Grant::Groupd,
            &[
                "z /etc/group 0664 - sysdeck-group -",
                "z /etc/gshadow 0660 - sysdeck-group -",
            ],
        ),
        (
            Grant::Repod,
            &[
                "z /etc/yum.repos.d 1775 root sysdeck-repo -",
                "z /etc/yum.repos.d/*.repo 0664 - sysdeck-repo -",
                "z /etc/pki/rpm-gpg 1775 root sysdeck-repo -",
                "z /etc/apt/sources.list.d 1775 root sysdeck-repo -",
                "z /etc/apt/sources.list 0664 - sysdeck-repo -",
                "z /etc/apt/sources.list.d/*.list 0664 - sysdeck-repo -",
                "z /etc/apt/sources.list.d/*.sources 0664 - sysdeck-repo -",
                "z /etc/apt/keyrings 1775 root sysdeck-repo -",
            ],
        ),
        (
            Grant::Netd,
            &[
                "z /etc/netplan 1775 root sysdeck-net -",
                "z /etc/netplan/*.yaml 0660 - sysdeck-net -",
            ],
        ),
        (
            Grant::Selinuxd,
            &[
                "z /sys/fs/selinux/enforce 0664 root sysdeck-selinux -",
                "z /sys/fs/selinux/commit_pending_bools 0664 root sysdeck-selinux -",
                "z /sys/fs/selinux/booleans/* 0664 root sysdeck-selinux -",
            ],
        ),
        (
            Grant::Sysctld,
            &["z /etc/sysctl.d/90-sysdeck.conf 0664 root sysdeck-sysctl -"],
        ),
        (
            Grant::Logindd,
            &["z /etc/systemd/logind.conf.d/90-sysdeck.conf 0664 root sysdeck-logind -"],
        ),
        // Udev gives their files; the copy of the file is only the sign that the grant is on.
        (Grant::Powerd, &[]),
        (Grant::Fand, &[]),
        (Grant::Gpud, &[]),
    ];
    for (grant, rules) in expected {
        let text = fs::read_to_string(packaged(grant)).unwrap();
        assert_eq!(lines(&text), rules, "{grant:?}");
        assert!(
            text.contains(&format!("sysdeck-grant enable {}", grant.name())),
            "{grant:?}: the file says how it is applied"
        );
    }
}

#[test]
fn every_grant_is_read_by_the_tool_and_gives_to_one_group_that_the_package_makes() {
    for (grant, group) in Grant::ALL.into_iter().zip(GROUPS) {
        let text = fs::read_to_string(packaged(grant)).unwrap();
        let rules = rules::parse(&text).unwrap();
        assert_eq!(rules.is_empty(), !grant.devices().is_empty(), "{grant:?}");
        for rule in &rules {
            assert_eq!(rule.kind, Kind::Adjust, "{grant:?}: {}", rule.path);
            assert_eq!(rule.grantee(), Some(group), "{grant:?}: {}", rule.path);
        }
        assert!(
            SYSUSERS
                .lines()
                .any(|line| line.starts_with(&format!("u {group} "))),
            "{group} is not made by sysusers"
        );
    }
}

/// The scripts that udev runs, each with the grant whose copy says it is on, and its group.
const SCRIPTS: [(&str, Grant, &str); 5] = [
    (
        include_str!("../../../packaging/libexec/sysdeck-power-permissions"),
        Grant::Powerd,
        "sysdeck-power",
    ),
    (
        include_str!("../../../packaging/libexec/sysdeck-saving-permissions"),
        Grant::Powerd,
        "sysdeck-power",
    ),
    (
        include_str!("../../../packaging/libexec/sysdeck-charge-permissions"),
        Grant::Powerd,
        "sysdeck-power",
    ),
    (
        include_str!("../../../packaging/libexec/sysdeck-fan-permissions"),
        Grant::Fand,
        "sysdeck-fan",
    ),
    (
        include_str!("../../../packaging/libexec/sysdeck-gpu-permissions"),
        Grant::Gpud,
        "sysdeck-gpu",
    ),
];

/// Finding A-68 of the audit of 2026-12-29: udev gave the files of `/sys` as soon as the package
/// was installed. Each script gives them only while its grant is on, and takes back otherwise.
#[test]
fn the_files_that_udev_gives_are_given_only_while_their_grant_is_on() {
    for (script, grant, group) in SCRIPTS {
        let applied = Layout::system().tmpfiles.join(Layout::applied_name(grant));
        assert!(
            script.contains(&format!("granted={}\n", applied.display())),
            "{grant:?}"
        );
        assert!(script.contains(&format!("group={group}\n")), "{grant:?}");
        assert!(script.contains("if [ -e \"$granted\" ]; then"), "{grant:?}");
        assert!(script.contains("/usr/bin/chgrp root \"$1\""), "{grant:?}");
        assert!(script.contains("/usr/bin/chmod g-w \"$1\""), "{grant:?}");
        // Every file goes through the one place that looks at the grant.
        let direct = script
            .lines()
            .filter(|line| line.contains("chgrp") || line.contains("chmod"))
            .count();
        assert_eq!(direct, 4, "{grant:?}: only the function changes files");
    }
}

#[test]
fn the_grants_are_installed_where_tmpfiles_does_not_read_and_nothing_applies_them() {
    let value = |name: &str| {
        MAKEFILE
            .lines()
            .find_map(|line| line.strip_prefix(name)?.trim_start().strip_prefix("?= "))
            .unwrap_or_else(|| panic!("{name} is not set"))
    };
    assert_eq!(value("GRANTSDIR"), "$(DATADIR)/sysdeck/grants");
    assert_eq!(value("DATADIR"), "$(PREFIX)/share");
    assert_eq!(value("PREFIX"), "/usr");
    assert_eq!(
        Layout::system().grants.to_str(),
        Some("/usr/share/sysdeck/grants")
    );
    assert_eq!(value("TMPFILESDIR"), "$(PREFIX)/lib/tmpfiles.d");

    let names: Vec<_> = Grant::ALL.iter().map(|grant| grant.name()).collect();
    assert!(
        MAKEFILE.contains(&format!("GRANTS = {}\n", names.join(" "))),
        "the Makefile and the tool have the same grants"
    );
    assert!(MAKEFILE.contains(
        "\tfor g in $(GRANTS); do \\\n\t\tinstall -Dm0644 grants/$$g.conf $(DESTDIR)$(GRANTSDIR)/$$g.conf; \\\n\tdone\n"
    ));
    assert!(MAKEFILE.contains(
        "\ninstall-grants:\n\tinstall -Dm0755 $(TARGET)/sysdeck-grant $(DESTDIR)$(BINDIR)/sysdeck-grant\n"
    ));
    assert!(
        MAKEFILE.contains("\ninstall: install-grants\n"),
        "a package brings the grants and the tool"
    );
    // The only file put in a folder of tmpfiles is the one that gives nothing, and the only
    // mention of the tool is to install it and to take the grants away when the package goes.
    let into_tmpfiles: Vec<_> = MAKEFILE
        .lines()
        .filter(|line| line.contains("install ") && line.contains("TMPFILESDIR"))
        .collect();
    assert_eq!(
        into_tmpfiles,
        ["\tinstall -Dm0644 tmpfiles.conf $(DESTDIR)$(TMPFILESDIR)/sysdeck.conf"]
    );
    assert!(!MAKEFILE.contains("sysdeck-grant enable $"));
    assert!(!MAKEFILE.contains(" enable $$g"));
    let (_, activate) = MAKEFILE.split_once("\nactivate:\n").unwrap();
    assert!(!activate.contains("grant"), "activate gives nothing");
    assert!(activate.contains("systemd-tmpfiles --create $(TMPFILESDIR)/sysdeck.conf"));
    let (_, uninstall) = MAKEFILE.split_once("\nuninstall:\n").unwrap();
    assert!(uninstall.contains("sysdeck-grant --grants $(GRANTSDIR) disable $$g"));
}
