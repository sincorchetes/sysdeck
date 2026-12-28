//! `enable`: how things were is written down, the rules go where `systemd-tmpfiles` reads them and
//! it is told to apply that one file.

#![allow(clippy::unwrap_used)]

mod common;

use std::fs;
use std::os::unix::fs::MetadataExt;

use common::{Rig, packaged};
use sysdeck_grant::{Enabled, Error, Grant, enable};

#[test]
fn how_things_were_is_written_down_and_the_rules_are_copied_and_applied() {
    let rig = Rig::fresh();
    rig.put("/etc/gshadow", 0o640, "");
    let mut fake = rig.fake();
    let done = enable(&rig.layout, Grant::Groupd, &mut fake).unwrap();
    assert_eq!(done, Enabled { recorded: 2 });

    let own = fs::metadata(rig.dir.path()).unwrap();
    let (uid, gid) = (own.uid(), own.gid());
    let record = fs::read_to_string(rig.at(&rig.record(Grant::Groupd))).unwrap();
    assert_eq!(
        record,
        format!(
            "sysdeck-grant before 1\n{uid} {gid} 0644 /etc/group\n{uid} {gid} 0640 /etc/gshadow\n"
        )
    );
    assert_eq!(rig.mode(&rig.record(Grant::Groupd)), 0o600);
    assert_eq!(rig.mode("/var/lib/sysdeck/grants"), 0o700);

    let applied = rig.applied(Grant::Groupd);
    assert_eq!(
        fs::read(rig.at(&applied)).unwrap(),
        fs::read(packaged(Grant::Groupd)).unwrap()
    );
    assert_eq!(rig.mode(&applied), 0o644);
    assert_eq!(rig.mode("/etc/tmpfiles.d"), 0o755);
    assert_eq!(fake.calls, [rig.at(&applied)], "that one file, by its path");
    assert_eq!(rig.mode("/etc/group"), 0o664);
    assert_eq!(rig.mode("/etc/gshadow"), 0o660);
}

#[test]
fn only_what_is_there_and_what_the_rules_name_is_written_down() {
    let rig = Rig::fresh();
    rig.folder("/etc/yum.repos.d", 0o755);
    rig.put("/etc/yum.repos.d/a.repo", 0o644, "");
    rig.put("/etc/yum.repos.d/b.repo", 0o600, "");
    rig.put("/etc/yum.repos.d/.hidden.repo", 0o644, "");
    rig.put("/etc/yum.repos.d/note.txt", 0o644, "");
    let done = enable(&rig.layout, Grant::Repod, &mut rig.fake()).unwrap();
    assert_eq!(done.recorded, 3);
    let record = fs::read_to_string(rig.at(&rig.record(Grant::Repod))).unwrap();
    let paths: Vec<_> = record
        .lines()
        .skip(1)
        .map(|line| line.rsplit(' ').next().unwrap())
        .collect();
    assert_eq!(
        paths,
        [
            "/etc/yum.repos.d",
            "/etc/yum.repos.d/a.repo",
            "/etc/yum.repos.d/b.repo"
        ]
    );
    assert!(record.contains(" 0755 /etc/yum.repos.d\n") && record.contains(" 0600 /etc/yum"));
    assert_eq!(rig.mode("/etc/yum.repos.d"), 0o1775);
    assert_eq!(rig.mode("/etc/yum.repos.d/b.repo"), 0o664);
    assert_eq!(rig.mode("/etc/yum.repos.d/note.txt"), 0o644);
    assert!(!rig.exists("/etc/apt"), "nothing is made for a `z` rule");
}

#[test]
fn enabling_again_keeps_what_was_written_down_first_and_adds_what_is_new() {
    let rig = Rig::fresh();
    rig.folder("/etc/netplan", 0o755);
    rig.put("/etc/netplan/a.yaml", 0o600, "");
    let mut fake = rig.fake();
    assert_eq!(
        enable(&rig.layout, Grant::Netd, &mut fake)
            .unwrap()
            .recorded,
        2
    );
    let first = fs::read_to_string(rig.at(&rig.record(Grant::Netd))).unwrap();
    assert_eq!(rig.mode("/etc/netplan/a.yaml"), 0o660);

    assert_eq!(
        enable(&rig.layout, Grant::Netd, &mut fake)
            .unwrap()
            .recorded,
        0
    );
    let second = fs::read_to_string(rig.at(&rig.record(Grant::Netd))).unwrap();
    assert_eq!(first, second, "the granted modes are not how things were");
    assert!(second.contains(" 0600 /etc/netplan/a.yaml\n"));

    rig.put("/etc/netplan/b.yaml", 0o640, "");
    assert_eq!(
        enable(&rig.layout, Grant::Netd, &mut fake)
            .unwrap()
            .recorded,
        1
    );
    let third = fs::read_to_string(rig.at(&rig.record(Grant::Netd))).unwrap();
    assert!(third.contains(" 0600 /etc/netplan/a.yaml\n"));
    assert!(third.contains(" 0640 /etc/netplan/b.yaml\n"));
    assert_eq!(fake.calls.len(), 3);
}

#[test]
fn a_file_that_a_rule_makes_has_nothing_to_write_down() {
    let rig = Rig::fresh();
    let source = rig.layout.source(Grant::Groupd);
    rig.put(
        source.to_str().unwrap(),
        0o644,
        "d /etc/made 0755 root root -\nf /etc/made/own.conf 0664 root sysdeck-group -\n",
    );
    let done = enable(&rig.layout, Grant::Groupd, &mut rig.fake()).unwrap();
    assert_eq!(done.recorded, 0);
    let record = fs::read_to_string(rig.at(&rig.record(Grant::Groupd))).unwrap();
    assert_eq!(record, "sysdeck-grant before 1\n");
    assert_eq!(rig.mode("/etc/made"), 0o755);
    assert_eq!(rig.mode("/etc/made/own.conf"), 0o664);
}

/// The file of sysctl.d and the drop-in of logind are made at install, for root alone: the grant
/// finds them, and writes down that they were root's.
#[test]
fn the_one_file_of_a_service_is_written_down_as_roots_and_left_alone_if_it_is_not_there() {
    let rig = Rig::fresh();
    for (grant, file) in [
        (Grant::Sysctld, "/etc/sysctl.d/90-sysdeck.conf"),
        (Grant::Logindd, "/etc/systemd/logind.conf.d/90-sysdeck.conf"),
    ] {
        let none = enable(&rig.layout, grant, &mut rig.fake()).unwrap();
        assert_eq!(none.recorded, 0, "{grant:?}");
        assert!(!rig.exists(file), "a `z` rule makes nothing");

        rig.put(file, 0o644, "");
        let done = enable(&rig.layout, grant, &mut rig.fake()).unwrap();
        assert_eq!(done.recorded, 1, "{grant:?}");
        let record = fs::read_to_string(rig.at(&rig.record(grant))).unwrap();
        assert!(record.ends_with(&format!(" 0644 {file}\n")), "{record}");
        assert_eq!(rig.mode(file), 0o664);
    }
}

#[test]
fn when_the_rules_are_not_applied_the_grant_is_taken_away_again() {
    let rig = Rig::fresh();
    rig.put("/etc/gshadow", 0o640, "");
    let mut fake = rig.fake();
    fake.fail = Some("it ended 65".into());
    let failed = enable(&rig.layout, Grant::Groupd, &mut fake).unwrap_err();
    assert!(
        matches!(&failed, Error::NotApplied { why, undone: true } if why == "it ended 65"),
        "{failed}"
    );
    assert_eq!(fake.calls.len(), 1);
    assert_eq!(
        rig.mode("/etc/group"),
        0o644,
        "what was half applied is undone"
    );
    assert_eq!(rig.mode("/etc/gshadow"), 0o640);
    assert!(!rig.exists(&rig.applied(Grant::Groupd)));
    assert!(!rig.exists(&rig.record(Grant::Groupd)));
}

#[test]
fn a_group_that_is_not_there_stops_it_before_anything_is_written() {
    let rig = Rig::fresh();
    rig.put("/etc/group", 0o644, "root:x:0:\nsysdeck-repo:x:5:\n");
    let mut fake = rig.fake();
    let failed = enable(&rig.layout, Grant::Groupd, &mut fake).unwrap_err();
    assert!(
        matches!(&failed, Error::NoGroup(group) if group == "sysdeck-group"),
        "{failed}"
    );
    assert!(fake.calls.is_empty());
    assert!(!rig.exists(&rig.applied(Grant::Groupd)));
    assert!(!rig.exists(&rig.record(Grant::Groupd)));
}
