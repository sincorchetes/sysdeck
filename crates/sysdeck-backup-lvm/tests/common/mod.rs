#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Programs that are scripts of the shell's own builtins: they write the arguments they were
//! given to a log and print what the test put in a file, so the command lines can be checked
//! without LVM and without mounting anything.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::Duration;

use sysdeck_backup_lvm::{Exec, LvmRunner};
use sysdeck_backup_proc::ToolDirs;
use sysdeck_backup_snap::{LvRef, LvUuid, LvmName, SnapRef, SnapshotName};
use sysdeck_testutil::TempDir;

pub struct Bench {
    pub dir: TempDir,
}

pub fn uuid(n: u64) -> LvUuid {
    LvUuid::new(&format!("{n:038}")).unwrap()
}

pub fn name(text: &str) -> LvmName {
    LvmName::new(text).unwrap()
}

pub const SNAP: &str = "sysdeck-bak-20270115T080000Z-00000000000000ab";

pub fn snap(n: u64) -> SnapRef {
    SnapRef {
        vg: name("vg0"),
        name: SnapshotName::parse(SNAP).unwrap(),
        uuid: uuid(n),
    }
}

/// One row of `lvs` as the fake prints it.
pub fn row(
    lv: &str,
    n: u64,
    attr: &str,
    origin: &str,
    pool: &str,
    pct: [&str; 3],
    tags: &str,
) -> String {
    let [snap, data, meta] = pct;
    let uuid = uuid(n);
    format!("  vg0|{lv}|{uuid}|335544320|{attr}|{origin}|{pool}|{snap}|{data}|{meta}|{tags}\n")
}

impl Bench {
    pub fn new() -> Self {
        let bench = Self {
            dir: TempDir::new("lvm-bench"),
        };
        fs::create_dir(bench.bin()).unwrap();
        fs::create_dir(bench.mount_root()).unwrap();
        fs::create_dir(bench.dm_dir()).unwrap();
        bench.volumes("vg0/data\n");
        fs::set_permissions(bench.mount_root(), fs::Permissions::from_mode(0o700)).unwrap();
        for program in [
            "lvs", "vgs", "lvcreate", "lvchange", "lvremove", "blkid", "mount", "umount", "cp",
        ] {
            bench.program(program, "", 0);
        }
        bench
    }

    pub fn bin(&self) -> PathBuf {
        self.dir.path().join("bin")
    }

    pub fn mount_root(&self) -> PathBuf {
        self.dir.path().join("mnt")
    }

    /// The folder the runner looks in for the device nodes of device-mapper.
    pub fn dm_dir(&self) -> PathBuf {
        self.dir.path().join("dm")
    }

    pub fn log_file(&self) -> PathBuf {
        self.dir.path().join("log")
    }

    /// `name` prints `out` and exits with `status`; every call is logged.
    pub fn program(&self, program: &str, out: &str, status: i32) {
        let dir = self.dir.path().display();
        fs::write(self.dir.path().join(format!("{program}.out")), out).unwrap();
        fs::write(
            self.dir.path().join(format!("{program}.exit")),
            status.to_string(),
        )
        .unwrap();
        let script = format!(
            "#!/bin/sh\necho \"{program} $*\" >> {dir}/log\n\
             while IFS= read -r line; do echo \"$line\"; done < {dir}/{program}.out\n\
             read code < {dir}/{program}.exit\nexit \"$code\"\n"
        );
        let path = self.bin().join(program);
        fs::write(&path, script).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// A program that never ends.
    pub fn hang(&self, program: &str) {
        let path = self.bin().join(program);
        fs::write(&path, "#!/bin/sh\nwhile :; do :; done\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// `lvremove` that does what it says: the volume is gone from what `lvs` prints afterwards.
    pub fn lvremove_removes(&self) {
        let dir = self.dir.path().display();
        let script =
            format!("#!/bin/sh\necho \"lvremove $*\" >> {dir}/log\n: > {dir}/lvs.out\nexit 0\n");
        let path = self.bin().join("lvremove");
        fs::write(&path, script).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// The list of volumes that may be backed up, where the class program is told to read it.
    pub fn volumes_file(&self) -> PathBuf {
        self.dir.path().join("volumes")
    }

    pub fn volumes(&self, text: &str) {
        fs::write(self.volumes_file(), text).unwrap();
    }

    pub fn mountinfo(&self, text: &str) {
        fs::write(self.dir.path().join("mountinfo"), text).unwrap();
    }

    /// Every command line that was run, in order.
    pub fn log(&self) -> Vec<String> {
        fs::read_to_string(self.log_file())
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    pub fn runner(&self) -> LvmRunner {
        self.runner_with(Duration::from_secs(20))
    }

    pub fn runner_with(&self, deadline: Duration) -> LvmRunner {
        if !self.dir.path().join("mountinfo").exists() {
            self.mountinfo("");
        }
        LvmRunner::new(
            Exec::new(&ToolDirs::one(&self.bin()), deadline),
            &self.mount_root(),
        )
        .with_mountinfo(&self.dir.path().join("mountinfo"))
        .with_dm_dir(&self.dm_dir())
    }
}

pub const NO: [&str; 3] = ["", "", ""];
pub const DEV_SNAP: &str = "/dev/mapper/vg0-sysdeck--bak--20270115T080000Z--00000000000000ab";

pub fn origin_row() -> String {
    row("data", 1, "owi-aos---", "", "", NO, "")
}

pub fn snap_row(n: u64, tags: &str) -> String {
    row(SNAP, n, "sri-a-s---", "data", "", ["12.5", "", ""], tags)
}

pub fn pin() -> LvRef {
    LvRef {
        vg: name("vg0"),
        lv: name("data"),
        uuid: uuid(1),
    }
}

pub fn bench_with(rows: &str) -> Bench {
    let bench = Bench::new();
    bench.program("lvs", rows, 0);
    bench
}
