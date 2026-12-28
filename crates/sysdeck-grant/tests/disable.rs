//! `disable`: the rules are removed and what was written down is put back; and `list`, which says
//! where each grant stands.

#![allow(clippy::unwrap_used)]

mod common;

use std::fs;
use std::os::unix::fs::MetadataExt;

use common::Rig;
use sysdeck_grant::{Disabled, Grant, State, disable, enable, state};

#[test]
fn what_was_written_down_is_put_back_and_the_rules_are_removed() {
    let rig = Rig::fresh();
    rig.put("/etc/gshadow", 0o640, "");
    assert_eq!(state(&rig.layout, Grant::Groupd).unwrap(), State::Off);
    enable(&rig.layout, Grant::Groupd, &mut rig.fake()).unwrap();
    assert_eq!(state(&rig.layout, Grant::Groupd).unwrap(), State::On);
    assert_eq!(rig.mode("/etc/gshadow"), 0o660);

    let done = disable(&rig.layout, Grant::Groupd).unwrap();
    assert_eq!(
        done,
        Disabled {
            was_on: true,
            restored: 2,
            taken_back: 0,
            skipped: vec![],
        }
    );
    assert_eq!(rig.mode("/etc/group"), 0o644);
    assert_eq!(rig.mode("/etc/gshadow"), 0o640);
    assert!(!rig.exists(&rig.applied(Grant::Groupd)));
    assert!(!rig.exists(&rig.record(Grant::Groupd)));
    assert_eq!(state(&rig.layout, Grant::Groupd).unwrap(), State::Off);
}

#[test]
fn disabling_what_is_off_changes_nothing_and_is_no_error() {
    let rig = Rig::fresh();
    rig.put("/etc/gshadow", 0o640, "");
    let nothing = Disabled::default();
    assert_eq!(disable(&rig.layout, Grant::Groupd).unwrap(), nothing);
    enable(&rig.layout, Grant::Groupd, &mut rig.fake()).unwrap();
    disable(&rig.layout, Grant::Groupd).unwrap();
    assert_eq!(disable(&rig.layout, Grant::Groupd).unwrap(), nothing);
    assert_eq!(rig.mode("/etc/group"), 0o644);
    assert_eq!(rig.mode("/etc/gshadow"), 0o640);
}

#[test]
fn the_folders_and_the_files_of_a_pattern_go_back_each_to_its_own() {
    let rig = Rig::fresh();
    rig.folder("/etc/yum.repos.d", 0o755);
    rig.put("/etc/yum.repos.d/a.repo", 0o644, "");
    rig.put("/etc/yum.repos.d/b.repo", 0o600, "");
    rig.folder("/etc/apt/keyrings", 0o700);
    enable(&rig.layout, Grant::Repod, &mut rig.fake()).unwrap();
    assert_eq!(rig.mode("/etc/apt/keyrings"), 0o1775);
    // A file that is there since, and one that went: neither has a record to go back to.
    rig.put("/etc/yum.repos.d/new.repo", 0o664, "");
    fs::remove_file(rig.at("/etc/yum.repos.d/a.repo")).unwrap();

    let done = disable(&rig.layout, Grant::Repod).unwrap();
    assert_eq!((done.restored, done.taken_back), (3, 0));
    assert!(done.skipped.is_empty());
    assert_eq!(rig.mode("/etc/yum.repos.d"), 0o755);
    assert_eq!(rig.mode("/etc/yum.repos.d/b.repo"), 0o600);
    assert_eq!(rig.mode("/etc/apt/keyrings"), 0o700);
    assert_eq!(
        rig.mode("/etc/yum.repos.d/new.repo"),
        0o664,
        "the group of the grant does not hold it here, so it is not the tool's to change"
    );
}

#[test]
fn a_record_is_what_is_put_back_not_what_is_guessed() {
    let rig = Rig::fresh();
    let own = fs::metadata(rig.dir.path()).unwrap();
    rig.put("/etc/group", 0o664, "root:x:0:\nsysdeck-group:x:7:\n");
    rig.put(
        &rig.record(Grant::Groupd),
        0o600,
        &format!(
            "sysdeck-grant before 1\n{} {} 0600 /etc/group\n{} {} 0640 /etc/not-of-the-grant\n",
            own.uid(),
            own.gid(),
            own.uid(),
            own.gid()
        ),
    );
    rig.put("/etc/not-of-the-grant", 0o666, "");
    let done = disable(&rig.layout, Grant::Groupd).unwrap();
    assert_eq!((done.was_on, done.restored, done.taken_back), (false, 1, 0));
    assert_eq!(rig.mode("/etc/group"), 0o600);
    assert_eq!(
        rig.mode("/etc/not-of-the-grant"),
        0o666,
        "a path the rules do not name is not touched, whatever a record says"
    );
}

#[test]
fn every_grant_of_the_package_is_off_on_a_machine_nothing_was_given_on() {
    let rig = Rig::fresh();
    rig.put("/etc/gshadow", 0o640, "");
    rig.folder("/etc/yum.repos.d", 0o755);
    rig.folder("/etc/netplan", 0o755);
    rig.put("/etc/sysctl.d/90-sysdeck.conf", 0o644, "");
    for grant in Grant::ALL {
        assert_eq!(state(&rig.layout, grant).unwrap(), State::Off, "{grant:?}");
    }
    assert!(
        !rig.exists("/var/lib/sysdeck"),
        "list writes nothing, not even its folder"
    );
}
