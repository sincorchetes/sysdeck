//! The bounds: how many paths a grant may have, and how long the files it reads may be.

#![allow(clippy::unwrap_used)]

mod common;

use std::fs;

use common::Rig;
use sysdeck_grant::{Error, Grant, MOST_PATHS, disable, enable};

#[test]
fn a_grant_has_at_most_so_many_paths_and_one_more_is_refused() {
    let rig = Rig::fresh();
    rig.folder("/etc/yum.repos.d", 0o755);
    // The folder and its files: exactly as many as a record holds.
    for n in 1..MOST_PATHS {
        fs::write(rig.at(&format!("/etc/yum.repos.d/{n}.repo")), b"").unwrap();
    }
    let mut fake = rig.fake();
    let done = enable(&rig.layout, Grant::Repod, &mut fake).unwrap();
    assert_eq!(done.recorded, MOST_PATHS);
    let record = fs::read_to_string(rig.at(&rig.record(Grant::Repod))).unwrap();
    assert_eq!(record.lines().count(), MOST_PATHS + 1);

    // One path more, of another rule: nothing is written down or applied.
    rig.folder("/etc/apt/keyrings", 0o755);
    let failed = enable(&rig.layout, Grant::Repod, &mut fake).unwrap_err();
    assert!(
        matches!(&failed, Error::TooMany(path) if path.to_str() == Some("/etc/apt/keyrings")),
        "{failed}"
    );
    assert_eq!(fake.calls.len(), 1);
    let kept = fs::read_to_string(rig.at(&rig.record(Grant::Repod))).unwrap();
    assert_eq!(kept, record);
    assert_eq!(rig.mode("/etc/apt/keyrings"), 0o755);

    fs::remove_dir(rig.at("/etc/apt/keyrings")).unwrap();
    let undone = disable(&rig.layout, Grant::Repod).unwrap();
    assert_eq!(undone.restored, MOST_PATHS);
}

#[test]
fn a_folder_with_more_entries_than_are_read_is_refused_by_its_name() {
    let rig = Rig::fresh();
    rig.folder("/etc/yum.repos.d", 0o755);
    for n in 0..=MOST_PATHS {
        fs::write(rig.at(&format!("/etc/yum.repos.d/{n}.txt")), b"").unwrap();
    }
    let mut fake = rig.fake();
    let failed = enable(&rig.layout, Grant::Repod, &mut fake).unwrap_err();
    assert!(
        matches!(&failed, Error::TooMany(folder) if folder.to_str() == Some("/etc/yum.repos.d")),
        "{failed}"
    );
    assert!(fake.calls.is_empty());
    assert!(!rig.exists(&rig.applied(Grant::Repod)));
    assert!(!rig.exists(&rig.record(Grant::Repod)));
}

#[test]
fn the_groups_of_a_machine_are_read_up_to_four_mebibytes() {
    let rig = Rig::fresh();
    let groups = fs::read_to_string(rig.at("/etc/group")).unwrap();
    let filler = "filler:x:1:\n".repeat(2 * 1024 * 1024 / 12);
    rig.put("/etc/group", 0o644, &format!("{filler}{groups}"));
    enable(&rig.layout, Grant::Groupd, &mut rig.fake()).unwrap();
    disable(&rig.layout, Grant::Groupd).unwrap();

    let too_long = "filler:x:1:\n".repeat(4 * 1024 * 1024 / 12 + 1);
    rig.put("/etc/group", 0o644, &too_long);
    let failed = enable(&rig.layout, Grant::Groupd, &mut rig.fake()).unwrap_err();
    assert!(
        matches!(&failed, Error::Io { path, .. } if path.to_str() == Some("/etc/group")),
        "{failed}"
    );
}
