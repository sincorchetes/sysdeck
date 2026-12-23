#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::os::unix::net::UnixListener;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;

use sysdeck_backup_cycle::Paths;
use sysdeck_backup_snap::*;
use sysdeck_backup_wire::{Class, serve};
use sysdeck_testutil::TempDir;

pub const NOW: u64 = 1_800_000_000;
pub const SNAP: &str = "sysdeck-bak-20270115T080000Z-00000000000000ab";

pub fn uuid(n: u64) -> LvUuid {
    LvUuid::new(&format!("{n:038}")).unwrap()
}

pub fn name(text: &str) -> LvmName {
    LvmName::new(text).unwrap()
}

pub fn pin() -> LvRef {
    LvRef {
        vg: name("vg0"),
        lv: name("data"),
        uuid: uuid(1),
    }
}

pub fn origin() -> Inspection {
    Inspection {
        at: pin(),
        bytes: 40 << 30,
        fs: FsKind::Xfs,
        layer: Layer::Classic,
        vg_free: 100 << 30,
        pool: None,
    }
}

/// A machine: the two classes behind real sockets with the fake at the bottom, a folder of
/// state, a folder for the mounts and a list of volumes.
pub struct World {
    pub dir: TempDir,
    pub paths: Paths,
    pub fake: Arc<Mutex<FakeRunner>>,
}

impl World {
    /// With the classes listening, and the volume `vg0/data` known to the fake (uuid 1).
    pub fn new(volumes: &str) -> Self {
        let world = Self::silent(volumes);
        world.fake.lock().unwrap().seed("data", false, None);
        for (path, class) in [
            (&world.paths.snapshot_socket, Class::Snapshot),
            (&world.paths.mount_socket, Class::Mount),
        ] {
            let listener = UnixListener::bind(path).unwrap();
            let fake = Arc::clone(&world.fake);
            thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let mut fake = fake.lock().unwrap();
                    let _ = serve(class, &stream, &stream, &mut *fake);
                }
            });
        }
        world
    }

    /// The same machine with nobody listening on the sockets of the classes.
    pub fn silent(volumes: &str) -> Self {
        let dir = TempDir::new("cycle");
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
        std::fs::create_dir(&paths.state_dir).unwrap();
        std::fs::create_dir(&paths.mount_root).unwrap();
        std::fs::create_dir(&paths.history).unwrap();
        std::fs::write(&paths.volumes, volumes).unwrap();
        let fake = Arc::new(Mutex::new(FakeRunner::new(origin())));
        Self { dir, paths, fake }
    }

    pub fn state_files(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.paths.state_dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    pub fn calls(&self) -> usize {
        self.fake.lock().unwrap().calls.len()
    }

    pub fn mount_of(&self, run: u64) -> std::path::PathBuf {
        self.paths.mount_root.join(format!("{run:016x}"))
    }

    pub fn leftovers(&self) -> (Vec<String>, Vec<std::path::PathBuf>) {
        let fake = self.fake.lock().unwrap();
        let snaps = fake
            .snapshots()
            .into_iter()
            .filter(|n| n != "data")
            .collect();
        (snaps, fake.mounts())
    }
}

pub fn exists(path: &Path) -> bool {
    path.exists()
}
