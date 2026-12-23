//! A machine for the runs on a subvolume: the two classes of Btrfs listening on real sockets, with a
//! Btrfs in memory behind them, and the paths of the driver pointing at them.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::os::unix::net::UnixListener;
use std::sync::{Arc, Mutex};
use std::thread;

use sysdeck_backup_btrfs::{FakeBtrfs, Inspection, SubvolUuid};
use sysdeck_backup_cycle::{Paths, Ran, Trial, run_cycle};
use sysdeck_backup_snap::{Capture, FsUuid, RunId, Source, SubvolumePath};
use sysdeck_backup_wire::{Class, CycleRequest, serve_btrfs};
use sysdeck_testutil::TempDir;

use crate::common::NOW;

pub const FS: &str = "d850e6f5-459f-44da-b3be-9a0168fd2c10";
pub const HOME: &str = "1aa71392-2c05-d64a-a03f-37245336b958";

pub fn fs() -> FsUuid {
    FsUuid::new(FS).unwrap()
}

pub fn subvolume() -> SubvolumePath {
    SubvolumePath::new("@home").unwrap()
}

pub fn plain() -> Inspection {
    Inspection {
        id: 256,
        uuid: SubvolUuid::new(HOME).unwrap(),
        writable: true,
        missing: 0,
        free: 1 << 40,
        unallocated: 1 << 39,
        metadata_free: 1 << 30,
        nested: 0,
        mounted_inside: 0,
    }
}

pub fn on_subvolume() -> CycleRequest {
    CycleRequest {
        source: Source::Btrfs {
            fs: fs(),
            subvolume: subvolume(),
        },
    }
}

pub struct Machine {
    _dir: TempDir,
    pub paths: Paths,
    pub btrfs: Arc<Mutex<FakeBtrfs>>,
}

impl Machine {
    /// The two classes of Btrfs listening, `@home` known to the fake, and this list of volumes.
    pub fn new(volumes: &str) -> Self {
        let dir = TempDir::new("cbtrfs");
        let at = |p: &str| dir.path().join(p);
        let paths = Paths {
            state_dir: at("state"),
            mount_root: at("mnt"),
            snapshot_socket: at("snapshot.sock"),
            mount_socket: at("mount.sock"),
            zfs_snapshot_socket: at("zs.sock"),
            zfs_mount_socket: at("zm.sock"),
            btrfs_snapshot_socket: at("bs.sock"),
            btrfs_mount_socket: at("bm.sock"),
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
        let btrfs = Arc::new(Mutex::new(FakeBtrfs::new().with_subvolume(
            &fs(),
            &subvolume(),
            plain(),
        )));
        for (path, class) in [
            (&paths.btrfs_snapshot_socket, Class::BtrfsSnapshot),
            (&paths.btrfs_mount_socket, Class::BtrfsMount),
        ] {
            let listener = UnixListener::bind(path).unwrap();
            let btrfs = Arc::clone(&btrfs);
            thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let mut btrfs = btrfs.lock().unwrap();
                    let _ = serve_btrfs(class, &stream, &stream, &mut *btrfs);
                }
            });
        }
        Self {
            _dir: dir,
            paths,
            btrfs,
        }
    }

    pub fn run(&self, request: &CycleRequest, id: u64) -> (Option<Ran>, String) {
        self.run_with(request, id, &mut Trial)
    }

    pub fn run_with(
        &self,
        request: &CycleRequest,
        id: u64,
        capture: &mut impl Capture,
    ) -> (Option<Ran>, String) {
        let mut out = Vec::new();
        let ran = run_cycle(&self.paths, request, RunId::new(id), NOW, &mut out, capture);
        (ran, String::from_utf8(out).unwrap())
    }

    pub fn log(&self) -> Vec<String> {
        self.btrfs.lock().unwrap().log.clone()
    }

    pub fn steps(&self) -> usize {
        self.log().len()
    }

    /// The snapshots and the mounts that are left.
    pub fn leftovers(&self) -> (usize, usize) {
        let btrfs = self.btrfs.lock().unwrap();
        (btrfs.snapshots().len(), btrfs.mounts().len())
    }

    pub fn state_files(&self) -> usize {
        std::fs::read_dir(&self.paths.state_dir).unwrap().count()
    }
}

/// A copy that makes a receipt, as the class that copies does.
pub struct Copies;

impl Capture for Copies {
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

/// The id of a sweep, as the system would give it.
pub fn guard() -> Option<RunId> {
    Some(RunId::new(0xee))
}
