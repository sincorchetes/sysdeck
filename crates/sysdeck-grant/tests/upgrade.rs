//! A machine that had the package that gave every grant at install: the group of each service
//! holds its files, there is no file in `/etc/tmpfiles.d` and no record. Nothing is taken away by
//! the upgrade; `list` says "on, from before", and `disable` works with no record.

#![allow(clippy::unwrap_used)]

mod common;

use std::fs;

use common::Rig;
use sysdeck_grant::{Grant, State, disable, enable, state};

fn old_machine() -> Rig {
    let rig = Rig::given_at_install();
    rig.put("/etc/gshadow", 0o660, "");
    fs::set_permissions(
        rig.at("/etc/group"),
        std::os::unix::fs::PermissionsExt::from_mode(0o664),
    )
    .unwrap();
    rig.folder("/etc/yum.repos.d", 0o1775);
    rig.put("/etc/yum.repos.d/a.repo", 0o664, "");
    rig.put("/etc/yum.repos.d/note.txt", 0o664, "");
    rig.put("/etc/sysctl.d/90-sysdeck.conf", 0o664, "");
    rig
}

#[test]
fn a_grant_given_at_install_is_on_from_before() {
    let rig = old_machine();
    for grant in [Grant::Groupd, Grant::Repod, Grant::Sysctld] {
        assert_eq!(
            state(&rig.layout, grant).unwrap(),
            State::FromBefore,
            "{grant:?}"
        );
    }
    // Its paths are not there, so nothing says it was given.
    for grant in [Grant::Netd, Grant::Selinuxd, Grant::Logindd] {
        assert_eq!(state(&rig.layout, grant).unwrap(), State::Off, "{grant:?}");
    }
}

#[test]
fn with_no_record_what_the_group_holds_loses_its_right_to_write() {
    let rig = old_machine();
    let done = disable(&rig.layout, Grant::Groupd).unwrap();
    assert_eq!((done.was_on, done.restored, done.taken_back), (false, 0, 2));
    assert!(done.skipped.is_empty());
    assert_eq!(rig.mode("/etc/group"), 0o644);
    assert_eq!(rig.mode("/etc/gshadow"), 0o640);

    let done = disable(&rig.layout, Grant::Repod).unwrap();
    assert_eq!((done.restored, done.taken_back), (0, 2));
    assert_eq!(rig.mode("/etc/yum.repos.d"), 0o1755);
    assert_eq!(rig.mode("/etc/yum.repos.d/a.repo"), 0o644);
    assert_eq!(
        rig.mode("/etc/yum.repos.d/note.txt"),
        0o664,
        "not of the grant"
    );

    let done = disable(&rig.layout, Grant::Sysctld).unwrap();
    assert_eq!(done.taken_back, 1);
    assert_eq!(rig.mode("/etc/sysctl.d/90-sysdeck.conf"), 0o644);
    assert!(
        rig.exists("/etc/sysctl.d/90-sysdeck.conf"),
        "it is not removed"
    );
}

#[test]
fn enabling_what_was_given_before_writes_down_nothing_as_how_it_was() {
    let rig = old_machine();
    let done = enable(&rig.layout, Grant::Groupd, &mut rig.fake()).unwrap();
    assert_eq!(
        done.recorded, 0,
        "the granted modes are not how things were"
    );
    let record = fs::read_to_string(rig.at(&rig.record(Grant::Groupd))).unwrap();
    assert_eq!(record, "sysdeck-grant before 1\n");
    assert_eq!(state(&rig.layout, Grant::Groupd).unwrap(), State::On);

    let done = disable(&rig.layout, Grant::Groupd).unwrap();
    assert_eq!((done.was_on, done.restored, done.taken_back), (true, 0, 2));
    assert_eq!(rig.mode("/etc/group"), 0o644);
    assert_eq!(rig.mode("/etc/gshadow"), 0o640);
    assert!(!rig.exists(&rig.record(Grant::Groupd)));
}

#[test]
fn a_group_that_is_gone_leaves_what_has_no_record_alone() {
    let rig = old_machine();
    rig.put("/etc/group", 0o664, "root:x:0:\n");
    let done = disable(&rig.layout, Grant::Groupd).unwrap();
    assert_eq!((done.restored, done.taken_back), (0, 0));
    assert_eq!(rig.mode("/etc/gshadow"), 0o660);
    assert_eq!(state(&rig.layout, Grant::Groupd).unwrap(), State::Off);
}
