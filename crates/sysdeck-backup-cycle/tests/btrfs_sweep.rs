//! The sweep of the file systems that root listed, and the program that takes the sockets of Btrfs
//! from its options.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod btrfs_machine;
mod common;

use btrfs_machine::{FS, HOME, Machine, fs, guard};
use common::NOW;
use sysdeck_backup_btrfs::{SnapRef, SubvolUuid};
use sysdeck_backup_cycle::sweep_btrfs;
use sysdeck_backup_snap::{RunId, SnapshotName};

fn ours(run: u64) -> SnapRef {
    SnapRef {
        fs: fs(),
        name: SnapshotName::new(NOW, RunId::new(run)).unwrap(),
        id: 300,
        uuid: SubvolUuid::new("01f21dd2-2be3-bf40-afdf-93d0f5391a09").unwrap(),
        parent: SubvolUuid::new(HOME).unwrap(),
    }
}

#[test]
fn the_sweep_leaves_a_snapshot_of_a_run_that_is_alive_and_one_that_is_not_ours() {
    let machine = Machine::new(&format!("btrfs:{FS}/@home\n"));
    {
        let mut btrfs = machine.btrfs.lock().unwrap();
        btrfs.plant(&ours(0xcd), None, None);
        btrfs.plant_foreign("@home-daily");
    }
    let lock =
        sysdeck_backup_lvm::RunLock::take(&machine.paths.state_dir, RunId::new(0xcd)).unwrap();
    let alive = sweep_btrfs(&machine.paths, guard).unwrap().unwrap();
    assert_eq!(
        (alive.removed, alive.kept.len(), alive.is_clean()),
        (0, 1, false)
    );
    lock.release();
    let dead = sweep_btrfs(&machine.paths, guard).unwrap().unwrap();
    assert_eq!((dead.removed, dead.is_clean()), (1, true));
    let btrfs = machine.btrfs.lock().unwrap();
    assert!(btrfs.foreign().contains("@home-daily"));
    assert_eq!(
        btrfs.mounts().len(),
        0,
        "the top of the sweep is given back"
    );
    drop(btrfs);
    assert_eq!(machine.state_files(), 0, "so is the lock of the sweep");
}

#[test]
fn the_sweep_asks_each_file_system_once_however_many_subvolumes_are_listed() {
    let other = "00000000-0000-4000-8000-000000000001";
    let machine = Machine::new(&format!(
        "btrfs:{FS}/@home\nbtrfs:{FS}/@var\nbtrfs:{other}/@home\n"
    ));
    sweep_btrfs(&machine.paths, guard).unwrap().unwrap();
    let tops = machine
        .log()
        .iter()
        .filter(|l| l.starts_with("mount_top "))
        .count();
    assert_eq!(tops, 2);
}

#[test]
fn a_file_system_that_cannot_be_read_is_unread_and_the_sweep_is_not_clean() {
    let machine = Machine::new(&format!("btrfs:{FS}/@home\n"));
    machine
        .btrfs
        .lock()
        .unwrap()
        .fail("ours", sysdeck_backup_snap::RunnerError::Failed);
    let report = sweep_btrfs(&machine.paths, guard).unwrap().unwrap();
    assert_eq!((report.unread, report.is_clean()), (1, false));
    assert_eq!(machine.leftovers(), (0, 0), "the top is given back anyway");
}

#[test]
fn a_machine_with_no_subvolume_asks_nothing_of_the_classes_of_btrfs_when_it_sweeps() {
    let machine = Machine::new("vg0/data\nzfs:tank/home\n");
    // No id is asked for when there is nothing to sweep.
    assert_eq!(sweep_btrfs(&machine.paths, || None), Ok(None));
    assert_eq!(sweep_btrfs(&machine.paths, guard), Ok(None));
    assert_eq!(machine.steps(), 0);
    assert_eq!(machine.state_files(), 0, "not even a lock was made");
    std::fs::remove_file(&machine.paths.volumes).unwrap();
    assert!(
        sweep_btrfs(&machine.paths, guard).is_err(),
        "a list that is not there is an error"
    );
}

#[test]
fn a_sweep_with_no_id_for_its_lock_does_nothing() {
    let machine = Machine::new(&format!("btrfs:{FS}/@home\n"));
    assert!(sweep_btrfs(&machine.paths, || None).is_err());
    assert_eq!(machine.steps(), 0);
    assert_eq!(machine.state_files(), 0);
}

#[test]
fn the_sweep_that_cannot_have_its_lock_does_nothing() {
    let machine = Machine::new(&format!("btrfs:{FS}/@home\n"));
    let held =
        sysdeck_backup_lvm::RunLock::take(&machine.paths.state_dir, RunId::new(0xee)).unwrap();
    assert!(sweep_btrfs(&machine.paths, guard).is_err());
    assert_eq!(machine.steps(), 0);
    held.release();
}

#[test]
fn the_program_takes_the_sockets_of_btrfs_from_its_options_and_runs_on_a_subvolume() {
    use std::io::{Read, Write};
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;
    use std::process::{Command, Stdio};
    let machine = Machine::new(&format!("btrfs:{FS}/@home\n"));
    let p = &machine.paths;
    let (mut client, server) = UnixStream::pair().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_sysdeck-backup-cycle"))
        .args(["--state-dir", p.state_dir.to_str().unwrap()])
        .args(["--mount-root", p.mount_root.to_str().unwrap()])
        .args(["--history", p.history.to_str().unwrap()])
        .args(["--volumes", p.volumes.to_str().unwrap()])
        .args([
            "--btrfs-snapshot-socket",
            p.btrfs_snapshot_socket.to_str().unwrap(),
        ])
        .args([
            "--btrfs-mount-socket",
            p.btrfs_mount_socket.to_str().unwrap(),
        ])
        .stdin(Stdio::from(OwnedFd::from(server.try_clone().unwrap())))
        .stdout(Stdio::from(OwnedFd::from(server)))
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    client
        .write_all(format!("cycle source=btrfs:{FS}/@home\n").as_bytes())
        .unwrap();
    client.shutdown(std::net::Shutdown::Write).unwrap();
    let mut reply = String::new();
    let _ = client.read_to_string(&mut reply);
    assert_eq!(child.wait().unwrap().code(), Some(0), "{reply}");
    let lines: Vec<&str> = reply.lines().collect();
    assert!(lines[0].starts_with("OK run="), "{reply}");
    assert_eq!(lines[1], "END state=done copied=0");
    assert_eq!(machine.leftovers(), (0, 0));
}

#[test]
fn the_sweep_of_the_program_reads_the_subvolumes_too() {
    use std::process::{Command, Stdio};
    let machine = Machine::new(&format!("btrfs:{FS}/@home\n"));
    machine.btrfs.lock().unwrap().plant(&ours(0xcd), None, None);
    let p = &machine.paths;
    let status = Command::new(env!("CARGO_BIN_EXE_sysdeck-backup-cycle"))
        .arg("sweep")
        .args(["--state-dir", p.state_dir.to_str().unwrap()])
        .args(["--mount-root", p.mount_root.to_str().unwrap()])
        .args(["--volumes", p.volumes.to_str().unwrap()])
        .args([
            "--btrfs-snapshot-socket",
            p.btrfs_snapshot_socket.to_str().unwrap(),
        ])
        .args([
            "--btrfs-mount-socket",
            p.btrfs_mount_socket.to_str().unwrap(),
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    // The classes of LVM are not listening here, so the sweep of volumes cannot be clean; the one of
    // subvolumes has done its part all the same.
    assert!(!status.success());
    assert_eq!(machine.leftovers(), (0, 0), "the snapshot was removed");
}
