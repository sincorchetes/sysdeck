//! A run on a ZFS dataset through the two classes of ZFS, which here are the real server with a
//! ZFS in memory behind a real socket, as the cycle tests do for LVM.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::os::unix::net::UnixListener;
use std::sync::{Arc, Mutex};
use std::thread;

use common::{NOW, name};
use sysdeck_backup_cycle::{Paths, Ran, Trial, run_cycle, succeeded, sweep_zfs};
use sysdeck_backup_snap::{RunId, RunnerError, SnapshotName, Source, State, ZfsName};
use sysdeck_backup_wire::{Class, CycleRequest, serve_zfs};
use sysdeck_backup_zfs::{CanMount, FakeZfs, Inspection, SnapRef, Snapshot};
use sysdeck_testutil::TempDir;

const GUID: u64 = 4242;

fn dataset() -> ZfsName {
    ZfsName::new("tank/home").unwrap()
}

fn plain() -> Inspection {
    Inspection {
        filesystem: true,
        guid: GUID,
        available: 10 << 30,
        canmount: CanMount::On,
        encrypted: false,
        key_loaded: false,
    }
}

struct Machine {
    _dir: TempDir,
    paths: Paths,
    zfs: Arc<Mutex<FakeZfs>>,
}

impl Machine {
    /// The two classes of ZFS listening, `tank/home` known to the fake, and this list of volumes.
    fn new(volumes: &str) -> Self {
        let dir = TempDir::new("cycle-zfs");
        let at = |p: &str| dir.path().join(p);
        let paths = Paths {
            state_dir: at("state"),
            mount_root: at("mnt"),
            snapshot_socket: at("snapshot.sock"),
            mount_socket: at("mount.sock"),
            zfs_snapshot_socket: at("zfs-snapshot.sock"),
            zfs_mount_socket: at("zfs-mount.sock"),
            btrfs_snapshot_socket: at("btrfs-snapshot.sock"),
            btrfs_mount_socket: at("btrfs-mount.sock"),
            cycle_socket: at("cycle.sock"),
            history: at("history"),
            volumes: at("volumes"),
            guests: at("guests"),
            guest_socket: at("guest.sock"),
        };
        for folder in [&paths.state_dir, &paths.mount_root, &paths.history] {
            std::fs::create_dir(folder).unwrap();
        }
        std::fs::write(&paths.volumes, volumes).unwrap();
        let zfs = Arc::new(Mutex::new(FakeZfs::new().with_dataset(&dataset(), plain())));
        for (path, class) in [
            (&paths.zfs_snapshot_socket, Class::ZfsSnapshot),
            (&paths.zfs_mount_socket, Class::ZfsMount),
        ] {
            let listener = UnixListener::bind(path).unwrap();
            let zfs = Arc::clone(&zfs);
            thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let mut zfs = zfs.lock().unwrap();
                    let _ = serve_zfs(class, &stream, &stream, &mut *zfs);
                }
            });
        }
        Self {
            _dir: dir,
            paths,
            zfs,
        }
    }

    fn run(&self, request: &CycleRequest, id: u64) -> (Option<Ran>, String) {
        let mut out = Vec::new();
        let ran = run_cycle(
            &self.paths,
            request,
            RunId::new(id),
            NOW,
            &mut out,
            &mut Trial,
        );
        (ran, String::from_utf8(out).unwrap())
    }

    fn steps(&self) -> usize {
        self.zfs.lock().unwrap().log.len()
    }

    fn leftovers(&self) -> (usize, usize) {
        let zfs = self.zfs.lock().unwrap();
        (zfs.snapshots().len(), zfs.mounts().len())
    }

    fn state_files(&self) -> usize {
        std::fs::read_dir(&self.paths.state_dir).unwrap().count()
    }
}

fn on_dataset() -> CycleRequest {
    CycleRequest {
        source: Source::Zfs(dataset()),
    }
}

#[test]
fn a_run_on_a_dataset_begins_says_so_ends_and_leaves_nothing() {
    let machine = Machine::new("zfs:tank/home /home\n");
    let (ran, said) = machine.run(&on_dataset(), 0xab);
    assert_eq!(said, "OK run=00000000000000ab\nEND state=done copied=0\n");
    assert!(succeeded(&ran));
    assert_eq!(machine.leftovers(), (0, 0));
    assert_eq!(machine.state_files(), 0, "no lock remains");
    let log = machine.zfs.lock().unwrap().log.clone();
    assert!(log[0].starts_with("inspect tank/home"), "{log:?}");
    assert!(log.iter().any(|l| l.starts_with("create ")), "{log:?}");
    assert!(log.iter().any(|l| l.starts_with("destroy ")), "{log:?}");
}

#[test]
fn a_dataset_that_is_not_on_the_list_is_refused_before_anything_is_asked_of_the_classes() {
    let machine = Machine::new("zfs:tank/other\nvg0/data\n");
    let (ran, said) = machine.run(&on_dataset(), 0xab);
    assert_eq!((said.as_str(), succeeded(&ran)), ("ERR refused\n", false));
    assert_eq!(machine.steps(), 0);
    assert_eq!(machine.state_files(), 0, "not even a lock was made");
}

#[test]
fn a_volume_of_lvm_is_not_a_dataset_and_a_dataset_is_not_a_volume() {
    let machine = Machine::new("zfs:tank/home\n");
    let lvm = CycleRequest::lvm(&name("tank"), &name("home"));
    let (ran, said) = machine.run(&lvm, 0xab);
    assert_eq!((said.as_str(), succeeded(&ran)), ("ERR refused\n", false));
    assert_eq!(machine.steps(), 0);
}

#[test]
fn a_list_with_both_kinds_serves_a_run_on_a_volume_and_asks_nothing_of_zfs() {
    let machine = Machine::new("vg0/data\nzfs:tank/home\n");
    let (_, said) = machine.run(&CycleRequest::lvm(&name("vg0"), &name("data")), 0xab);
    // The classes of LVM are not listening in this machine: the run says so and ZFS is not asked.
    assert_eq!(said, "ERR failed\n");
    assert_eq!(machine.steps(), 0);
    assert_eq!(machine.state_files(), 0);
}

#[test]
fn a_dataset_that_cannot_be_read_is_a_failure_that_gives_its_lock_back() {
    let machine = Machine::new("zfs:tank/home\n");
    machine
        .zfs
        .lock()
        .unwrap()
        .fail("inspect", RunnerError::Failed);
    let (ran, said) = machine.run(&on_dataset(), 0xab);
    assert_eq!((said.as_str(), ran.is_none()), ("ERR failed\n", true));
    assert_eq!(machine.leftovers(), (0, 0));
    assert_eq!(machine.state_files(), 0);
}

#[test]
fn a_run_that_fails_halfway_gives_everything_back_and_says_aborted() {
    let machine = Machine::new("zfs:tank/home\n");
    machine
        .zfs
        .lock()
        .unwrap()
        .fail("mount", RunnerError::Failed);
    let (ran, said) = machine.run(&on_dataset(), 0xab);
    assert_eq!(
        said,
        "OK run=00000000000000ab\nEND state=aborted copied=0\n"
    );
    assert_eq!(ran.unwrap().end, State::Aborted);
    assert_eq!(machine.leftovers(), (0, 0));
    assert_eq!(machine.state_files(), 0);
}

#[test]
fn a_run_that_cannot_give_something_back_is_dirty_and_the_sweep_takes_it() {
    let machine = Machine::new("zfs:tank/home\n");
    machine
        .zfs
        .lock()
        .unwrap()
        .fail("destroy", RunnerError::Busy);
    let (ran, said) = machine.run(&on_dataset(), 0xab);
    assert_eq!(said, "OK run=00000000000000ab\nEND state=dirty copied=0\n");
    assert_eq!(ran.unwrap().end, State::Dirty);
    assert_eq!(machine.leftovers().0, 1, "the snapshot is still there");
    machine.zfs.lock().unwrap().heal("destroy");
    let report = sweep_zfs(&machine.paths).unwrap().unwrap();
    assert_eq!((report.removed, report.is_clean()), (1, true));
    assert_eq!(machine.leftovers(), (0, 0));
}

#[test]
fn the_sweep_leaves_a_snapshot_of_a_run_that_is_alive_and_one_that_is_not_ours() {
    let machine = Machine::new("zfs:tank/home\n");
    let ours = SnapRef {
        snapshot: Snapshot::new(dataset(), SnapshotName::new(NOW, RunId::new(0xcd)).unwrap()),
        guid: 9,
    };
    {
        let mut zfs = machine.zfs.lock().unwrap();
        zfs.plant(&ours, false, None);
        zfs.plant_foreign("tank/home@daily");
    }
    let lock =
        sysdeck_backup_lvm::RunLock::take(&machine.paths.state_dir, RunId::new(0xcd)).unwrap();
    let alive = sweep_zfs(&machine.paths).unwrap().unwrap();
    assert_eq!(
        (alive.removed, alive.kept.len(), alive.is_clean()),
        (0, 1, false)
    );
    lock.release();
    let dead = sweep_zfs(&machine.paths).unwrap().unwrap();
    assert_eq!((dead.removed, dead.is_clean()), (1, true));
    assert!(
        machine
            .zfs
            .lock()
            .unwrap()
            .foreign()
            .contains("tank/home@daily")
    );
}

#[test]
fn a_machine_with_no_dataset_asks_nothing_of_the_classes_of_zfs_when_it_sweeps() {
    let machine = Machine::new("vg0/data\n");
    assert_eq!(sweep_zfs(&machine.paths), Ok(None));
    assert_eq!(machine.steps(), 0);
    std::fs::remove_file(&machine.paths.volumes).unwrap();
    assert!(
        sweep_zfs(&machine.paths).is_err(),
        "a list that is not there is an error"
    );
}

#[test]
fn the_calendar_is_told_of_a_failed_run_of_a_dataset_under_its_own_file() {
    let machine = Machine::new("zfs:tank/home\n");
    machine
        .zfs
        .lock()
        .unwrap()
        .fail("hold", RunnerError::Failed);
    machine.run(&on_dataset(), 0xab);
    let state = sysdeck_backup_state::read_of(&machine.paths.history, &Source::Zfs(dataset()))
        .unwrap()
        .unwrap();
    assert_eq!(
        state.last,
        Some((NOW, sysdeck_backup_state::Outcome::Failed))
    );
    let names: Vec<String> = std::fs::read_dir(&machine.paths.history)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names, ["zfs=tank~home"]);
}

/// A copy that makes a receipt, as the class that copies does.
struct Copies;

impl sysdeck_backup_snap::Capture for Copies {
    fn copy(
        &mut self,
        _from: &std::path::Path,
        _go_on: &mut dyn FnMut() -> bool,
    ) -> Result<sysdeck_backup_snap::Copied, sysdeck_backup_snap::CopyFailure> {
        Ok(sysdeck_backup_snap::Copied::Snapshot(
            sysdeck_backup_snap::Receipt::new(&"a".repeat(64)).unwrap(),
        ))
    }
}

#[test]
fn a_run_on_a_dataset_that_copied_says_its_snapshot_and_tells_the_calendar_it_is_done() {
    let machine = Machine::new("zfs:tank/home /home\n");
    let mut out = Vec::new();
    let ran = run_cycle(
        &machine.paths,
        &on_dataset(),
        RunId::new(0xab),
        NOW,
        &mut out,
        &mut Copies,
    );
    let said = String::from_utf8(out).unwrap();
    assert_eq!(
        said,
        format!(
            "OK run=00000000000000ab\nEND state=done copied=1 snapshot={}\n",
            "a".repeat(64)
        )
    );
    assert!(succeeded(&ran));
    let state = sysdeck_backup_state::read_of(&machine.paths.history, &Source::Zfs(dataset()))
        .unwrap()
        .unwrap();
    assert_eq!(state.ok, Some(NOW));
}

#[test]
fn the_summary_of_the_sweep_of_datasets_is_counts_and_nothing_from_the_system() {
    let machine = Machine::new("zfs:tank/home\n");
    machine
        .zfs
        .lock()
        .unwrap()
        .fail("destroy", RunnerError::Busy);
    machine.run(&on_dataset(), 0xab);
    let report = sweep_zfs(&machine.paths).unwrap().unwrap();
    assert_eq!(
        sysdeck_backup_cycle::zfs_summary(&report),
        "zfs removed=0 kept=1 unread=0"
    );
}

#[test]
fn the_program_takes_the_sockets_of_zfs_from_its_options_and_runs_on_a_dataset() {
    use std::io::{Read, Write};
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;
    use std::process::{Command, Stdio};
    let machine = Machine::new("zfs:tank/home\n");
    let p = &machine.paths;
    let (mut client, server) = UnixStream::pair().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_sysdeck-backup-cycle"))
        .args(["--state-dir", p.state_dir.to_str().unwrap()])
        .args(["--mount-root", p.mount_root.to_str().unwrap()])
        .args(["--history", p.history.to_str().unwrap()])
        .args(["--volumes", p.volumes.to_str().unwrap()])
        .args([
            "--zfs-snapshot-socket",
            p.zfs_snapshot_socket.to_str().unwrap(),
        ])
        .args(["--zfs-mount-socket", p.zfs_mount_socket.to_str().unwrap()])
        .stdin(Stdio::from(OwnedFd::from(server.try_clone().unwrap())))
        .stdout(Stdio::from(OwnedFd::from(server)))
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    client.write_all(b"cycle source=zfs:tank/home\n").unwrap();
    client.shutdown(std::net::Shutdown::Write).unwrap();
    let mut reply = String::new();
    let _ = client.read_to_string(&mut reply);
    assert_eq!(child.wait().unwrap().code(), Some(0), "{reply}");
    let lines: Vec<&str> = reply.lines().collect();
    assert!(lines[0].starts_with("OK run="), "{reply}");
    assert_eq!(lines[1], "END state=done copied=0");
    assert_eq!(machine.leftovers(), (0, 0));
}
