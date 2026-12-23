#![allow(clippy::unwrap_used)]

use std::fs;
use std::os::unix::fs::symlink;

use sysdeck_backup_guest::{DiskPin, OnAgentFailure, Wanted, render_profile};
use sysdeck_libvirt::{DomainUuid, sample_uuid};
use sysdeck_testutil::TempDir;

use super::*;

fn machine() -> Wanted {
    Wanted {
        uuid: DomainUuid::parse(&sample_uuid(0)).unwrap(),
        pin: DiskPin::from_bytes([1; 32]),
        on_agent_failure: OnAgentFailure::Abort,
        accept_inconsistent: false,
    }
}

#[test]
fn no_file_or_no_machine_is_nothing_to_freeze() {
    let dir = TempDir::new("cycle-profile");
    let file = dir.path().join("guests");
    assert_eq!(need(&file), Need::No);
    fs::write(&file, "").unwrap();
    assert_eq!(need(&file), Need::No);
    fs::write(&file, "# nothing yet\n").unwrap();
    assert_eq!(need(&file), Need::No);
}

#[test]
fn a_machine_in_the_profile_is_something_to_freeze() {
    let dir = TempDir::new("cycle-profile");
    let file = dir.path().join("guests");
    fs::write(&file, render_profile(&[machine()])).unwrap();
    assert_eq!(need(&file), Need::Yes);
}

#[test]
fn a_file_that_is_not_a_profile_is_not_taken_for_an_empty_one() {
    let dir = TempDir::new("cycle-profile");
    let file = dir.path().join("guests");
    for bytes in [
        b"garbage\n".to_vec(),
        vec![0xff, 0xfe],
        vec![b'a'; MAX_PROFILE_BYTES + 1],
    ] {
        fs::write(&file, &bytes).unwrap();
        assert_eq!(need(&file), Need::Unknown);
    }
    let real = dir.path().join("real");
    fs::write(&real, render_profile(&[machine()])).unwrap();
    let link = dir.path().join("link");
    symlink(&real, &link).unwrap();
    assert_eq!(need(&link), Need::Unknown);
    assert_eq!(need(dir.path()), Need::Unknown);
}

#[test]
fn a_profile_of_exactly_the_bound_is_read() {
    let dir = TempDir::new("cycle-profile");
    let file = dir.path().join("guests");
    let mut text = render_profile(&[machine()]);
    text.push_str(&"#".repeat(MAX_PROFILE_BYTES - text.len() - 1));
    text.push('\n');
    assert_eq!(text.len(), MAX_PROFILE_BYTES);
    fs::write(&file, &text).unwrap();
    assert_eq!(need(&file), Need::Yes);
    text.push('#');
    fs::write(&file, &text).unwrap();
    assert_eq!(need(&file), Need::Unknown);
}
