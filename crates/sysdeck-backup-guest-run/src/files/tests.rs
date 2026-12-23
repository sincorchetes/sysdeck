#![allow(clippy::unwrap_used)]

use std::fs;
use std::os::unix::fs::symlink;

use sysdeck_backup_guest::{DiskPin, MAX_PROFILE_BYTES, OnAgentFailure, render_profile};
use sysdeck_backup_snap::{LvmName, Source};
use sysdeck_libvirt::{DomainUuid, sample_uuid};
use sysdeck_testutil::TempDir;

use super::*;

fn wanted() -> Wanted {
    Wanted {
        uuid: DomainUuid::parse(&sample_uuid(0)).unwrap(),
        pin: DiskPin::from_bytes([7; 32]),
        on_agent_failure: OnAgentFailure::Abort,
        accept_inconsistent: false,
    }
}

#[test]
fn the_system_paths_are_the_ones_of_the_unit() {
    let paths = Paths::system();
    assert_eq!(paths.socket, Path::new("/run/sysdeck-backup-guest.sock"));
    assert_eq!(paths.folder_owner, 0);
    assert_eq!(paths.volumes, Path::new("/etc/sysdeck/backup-volumes"));
    assert_eq!(paths.guests, Path::new("/etc/sysdeck/backup-guests"));
    assert_eq!(paths.runtime, Path::new("/run/sysdeck-backup-guest"));
    assert_eq!(paths.state, Path::new("/var/lib/sysdeck-backup-guest"));
}

#[test]
fn the_volumes_are_read_and_what_cannot_be_read_is_no_volume() {
    let dir = TempDir::new("guest-run-files");
    let file = dir.path().join("volumes");
    fs::write(&file, "vg0/vms /var/lib/libvirt\nzfs:tank/vms /tank/vms\n").unwrap();
    let list = read_volumes(&file);
    assert_eq!(list.len(), 2);
    let lvm = Source::Lvm {
        vg: LvmName::new("vg0").unwrap(),
        lv: LvmName::new("vms").unwrap(),
    };
    assert_eq!(list.recorded_of(&lvm), Some("/var/lib/libvirt"));

    fs::write(&file, "not a volume\n").unwrap();
    assert!(read_volumes(&file).is_empty());
    fs::write(&file, vec![b'a'; (MAX_VOLUMES_BYTES + 1) as usize]).unwrap();
    assert!(read_volumes(&file).is_empty());
    assert!(read_volumes(&dir.path().join("none")).is_empty());
}

#[test]
fn a_link_a_folder_and_a_pipe_are_not_read() {
    let dir = TempDir::new("guest-run-files");
    let real = dir.path().join("real");
    fs::write(&real, "vg0/vms /var/lib/libvirt\n").unwrap();
    let link = dir.path().join("link");
    symlink(&real, &link).unwrap();
    assert!(read_volumes(&link).is_empty());
    assert!(read_volumes(dir.path()).is_empty());
    let fifo = dir.path().join("fifo");
    rustix::fs::mknodat(
        rustix::fs::CWD,
        &fifo,
        rustix::fs::FileType::Fifo,
        rustix::fs::Mode::from_raw_mode(0o600),
        0,
    )
    .unwrap();
    assert!(read_volumes(&fifo).is_empty());
    assert_eq!(read_profile(&fifo), None);
    assert_eq!(read_profile(&link), None);
}

#[test]
fn no_profile_is_no_machine_and_one_that_is_broken_is_not() {
    let dir = TempDir::new("guest-run-files");
    let file = dir.path().join("guests");
    assert_eq!(read_profile(&file), Some(Vec::new()));
    fs::write(&file, render_profile(&[wanted()])).unwrap();
    assert_eq!(read_profile(&file), Some(vec![wanted()]));
    fs::write(&file, "garbage\n").unwrap();
    assert_eq!(read_profile(&file), None);
    fs::write(&file, vec![b'a'; MAX_PROFILE_BYTES + 1]).unwrap();
    assert_eq!(read_profile(&file), None);
    fs::write(&file, [0xff, 0xfe]).unwrap();
    assert_eq!(read_profile(&file), None);
    fs::write(&file, "").unwrap();
    assert_eq!(read_profile(&file), Some(Vec::new()));
}
