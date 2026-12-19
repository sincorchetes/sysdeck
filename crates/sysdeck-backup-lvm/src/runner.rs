//! `SnapshotRunner` on the commands of LVM and mount. Nothing here decides anything: it does what
//! the run asks, after reading again that the volume is the one it was told about, and says only a
//! closed error when it cannot.

use std::fs::DirBuilder;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use sysdeck_backup_snap::{
    FsKind, Inspection, Layer, LvRef, LvmName, MAX_SEEN, Plan, PoolUse, RunnerError, SnapRef,
    SnapshotRunner, TAG, Tenths, Usage,
};

use crate::{
    exec::Exec,
    lvs::{COLUMNS, Row, SEPARATOR, parse_rows},
    mountinfo::{MOUNTINFO, Mount, read_mountinfo},
};

pub struct LvmRunner {
    pub(crate) exec: Exec,
    mount_root: PathBuf,
    mountinfo: PathBuf,
    dm_dir: PathBuf,
}

const DM_DIR: &str = "/dev/mapper";

/// The device-mapper name of a volume: each part with its dashes doubled.
pub fn dm_name(vg: &LvmName, lv: &LvmName) -> String {
    let escape = |name: &LvmName| name.as_str().replace('-', "--");
    format!("{}-{}", escape(vg), escape(lv))
}

pub fn dm_path(vg: &LvmName, lv: &LvmName) -> PathBuf {
    Path::new(DM_DIR).join(dm_name(vg, lv))
}

impl LvmRunner {
    /// Mount points are made only directly under `mount_root`, a folder only root may enter.
    pub fn new(exec: Exec, mount_root: &Path) -> Self {
        Self {
            exec,
            mount_root: mount_root.to_path_buf(),
            mountinfo: PathBuf::from(MOUNTINFO),
            dm_dir: PathBuf::from(DM_DIR),
        }
    }

    /// Reads the mount table from here instead of `/proc/self/mountinfo` (the tests of the
    /// commands, which cannot mount).
    pub fn with_mountinfo(mut self, path: &Path) -> Self {
        self.mountinfo = path.to_path_buf();
        self
    }

    /// Looks for the device nodes of device-mapper here instead of `/dev/mapper` (the tests).
    pub fn with_dm_dir(mut self, dir: &Path) -> Self {
        self.dm_dir = dir.to_path_buf();
        self
    }

    pub(crate) fn rows(&self, target: Option<&str>) -> Result<Vec<Row>, RunnerError> {
        let mut args = vec![
            "--noheadings",
            "--separator",
            SEPARATOR,
            "--units",
            "b",
            "--nosuffix",
            "-o",
            COLUMNS,
        ];
        args.extend(target);
        let out = self.exec.run("lvs", &args)?;
        if !out.ok {
            return Err(RunnerError::Failed);
        }
        Ok(parse_rows(&out.stdout, MAX_SEEN + 1))
    }

    /// One volume of a group, read now; `None` if it is not there.
    pub(crate) fn lookup(&self, vg: &LvmName, lv: &LvmName) -> Result<Option<Row>, RunnerError> {
        let rows = self.rows(Some(vg.as_str()))?;
        Ok(rows.into_iter().find(|row| row.vg == *vg && row.lv == *lv))
    }

    /// The pin of a volume as it is now: what the profile stores when it is applied.
    pub fn resolve(&self, vg: &LvmName, lv: &LvmName) -> Result<LvRef, RunnerError> {
        let row = self.lookup(vg, lv)?.ok_or(RunnerError::Gone)?;
        Ok(LvRef {
            vg: row.vg,
            lv: row.lv,
            uuid: row.uuid,
        })
    }

    fn fs_of(&self, device: &Path) -> Result<FsKind, RunnerError> {
        let device = device.to_str().ok_or(RunnerError::Failed)?;
        let out = self
            .exec
            .run("blkid", &["-o", "value", "-s", "TYPE", device])?;
        match (out.ok, out.stdout.trim()) {
            (true, "ext4") => Ok(FsKind::Ext4),
            (true, "xfs") => Ok(FsKind::Xfs),
            _ => Err(RunnerError::Failed),
        }
    }

    fn pool_use(&self, vg: &LvmName, pool: &LvmName) -> Result<PoolUse, RunnerError> {
        let row = self.lookup(vg, pool)?.ok_or(RunnerError::Gone)?;
        match (row.data_percent, row.meta_percent) {
            (Some(data), Some(meta)) => Ok(PoolUse { data, meta }),
            _ => Err(RunnerError::Failed),
        }
    }

    fn vg_free(&self, vg: &LvmName) -> Result<u64, RunnerError> {
        let args = [
            "--noheadings",
            "--units",
            "b",
            "--nosuffix",
            "-o",
            "vg_free",
        ];
        let out = self
            .exec
            .run("vgs", &[&args[..], &[vg.as_str()]].concat())?;
        out.stdout
            .trim()
            .parse()
            .ok()
            .filter(|_| out.ok)
            .ok_or(RunnerError::Failed)
    }

    /// Our snapshot as it is now: the same uuid and our tag, or the run must not act on it.
    fn ours(&self, snap: &SnapRef) -> Result<Row, RunnerError> {
        let lv = LvmName::new(snap.name.as_str()).map_err(|_| RunnerError::Failed)?;
        let row = self.lookup(&snap.vg, &lv)?.ok_or(RunnerError::Gone)?;
        if row.uuid != snap.uuid {
            return Err(RunnerError::Gone);
        }
        if row.tagged(TAG) {
            Ok(row)
        } else {
            Err(RunnerError::Failed)
        }
    }

    fn under_root(&self, at: &Path) -> Result<(), RunnerError> {
        if at.parent() == Some(self.mount_root.as_path()) {
            Ok(())
        } else {
            Err(RunnerError::Failed)
        }
    }

    pub(crate) fn mounts(&self) -> Result<Vec<Mount>, RunnerError> {
        read_mountinfo(&self.mountinfo).ok_or(RunnerError::Failed)
    }
}

impl SnapshotRunner for LvmRunner {
    fn inspect(&mut self, origin: &LvRef) -> Result<Inspection, RunnerError> {
        let row = self
            .lookup(&origin.vg, &origin.lv)?
            .ok_or(RunnerError::Gone)?;
        let layer = if row.pool.is_some() {
            Layer::Thin
        } else {
            Layer::Classic
        };
        let pool = match &row.pool {
            Some(pool) => Some(self.pool_use(&row.vg, pool)?),
            None => None,
        };
        Ok(Inspection {
            fs: self.fs_of(&dm_path(&row.vg, &row.lv))?,
            vg_free: self.vg_free(&row.vg)?,
            bytes: row.bytes,
            at: LvRef {
                vg: row.vg,
                lv: row.lv,
                uuid: row.uuid,
            },
            layer,
            pool,
        })
    }

    fn create(&mut self, plan: &Plan) -> Result<SnapRef, RunnerError> {
        let origin = format!("{}/{}", plan.origin.vg, plan.origin.lv);
        let size = plan.size.map(|bytes| format!("{bytes}b"));
        let mut args = vec!["-s", "-pr", "-n", plan.name.as_str(), "--addtag", TAG];
        if let Some(size) = &size {
            args.extend(["-L", size]);
        }
        args.push(&origin);
        if !self.exec.run("lvcreate", &args)?.ok {
            return Err(RunnerError::Failed);
        }
        let lv = LvmName::new(plan.name.as_str()).map_err(|_| RunnerError::Failed)?;
        let row = self
            .lookup(&plan.origin.vg, &lv)?
            .ok_or(RunnerError::Failed)?;
        if !row.tagged(TAG) || row.origin.as_ref() != Some(&plan.origin.lv) {
            return Err(RunnerError::Failed);
        }
        Ok(SnapRef {
            vg: row.vg,
            name: plan.name.clone(),
            uuid: row.uuid,
        })
    }

    fn activate(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        self.ours(snap)?;
        let target = format!("{}/{}", snap.vg, snap.name);
        let out = self.exec.run("lvchange", &["-ay", "-K", &target])?;
        if out.ok {
            Ok(())
        } else {
            Err(RunnerError::Failed)
        }
    }

    fn mount(&mut self, snap: &SnapRef, at: &Path, options: &str) -> Result<(), RunnerError> {
        self.under_root(at)?;
        let row = self.ours(snap)?;
        let device = dm_path(&row.vg, &row.lv);
        let fs = match self.fs_of(&device)? {
            FsKind::Ext4 => "ext4",
            FsKind::Xfs => "xfs",
        };
        DirBuilder::new()
            .mode(0o700)
            .create(at)
            .map_err(|_| RunnerError::Busy)?;
        let (device, at) = (device.to_string_lossy(), at.to_string_lossy());
        let out = self
            .exec
            .run("mount", &["-t", fs, "-o", options, &device, &at])?;
        if out.ok {
            Ok(())
        } else {
            Err(RunnerError::Failed)
        }
    }

    fn usage(&mut self, snap: &SnapRef) -> Result<Usage, RunnerError> {
        let row = self.ours(snap)?;
        if let Some(pool) = &row.pool {
            return Ok(Usage::Thin(self.pool_use(&row.vg, pool)?));
        }
        let invalid = row.invalid();
        let used = row.snap_percent.unwrap_or(Tenths::percent(100));
        Ok(Usage::Classic { used, invalid })
    }

    fn unmount(&mut self, at: &Path) -> Result<(), RunnerError> {
        self.under_root(at)?;
        let mounted = self.mounts()?.iter().any(|mount| mount.at == at);
        if mounted {
            let path = at.to_string_lossy();
            if !self.exec.run("umount", &[&path])?.ok {
                return Err(RunnerError::Busy);
            }
        }
        let _ = std::fs::remove_dir(at);
        if mounted {
            Ok(())
        } else {
            Err(RunnerError::Gone)
        }
    }

    fn remove(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        let row = self.ours(snap)?;
        let device = dm_path(&row.vg, &row.lv).to_string_lossy().into_owned();
        if self.mounts()?.iter().any(|mount| mount.source == device) {
            return Err(RunnerError::Busy);
        }
        let target = format!("{}/{}", snap.vg, snap.name);
        if !self.exec.run("lvremove", &["-f", &target])?.ok {
            return Err(RunnerError::Failed);
        }
        // The exit status is not enough. Without `CAP_SYS_ADMIN`, `lvremove` says "successfully
        // removed" with status 0, takes the volume out of the metadata and leaves its
        // device-mapper devices alive, which then hold the origin as a snapshot-origin (found by
        // the VM test of the sandbox). So the volume must be gone from `lvs` **and** from the
        // device nodes.
        let listed = matches!(self.lookup(&row.vg, &row.lv)?, Some(left) if left.uuid == snap.uuid);
        if listed || self.dm_dir.join(dm_name(&row.vg, &row.lv)).exists() {
            return Err(RunnerError::Failed);
        }
        Ok(())
    }
}
