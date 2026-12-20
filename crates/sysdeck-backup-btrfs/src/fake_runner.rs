//! The runner of the fake: each step of `BtrfsRunner` on the Btrfs in memory.

use std::path::Path;

use sysdeck_backup_snap::{FsUuid, RunId, RunnerError, SnapshotName, SubvolumePath};

use crate::{
    Pin, SnapRef,
    fake::{FakeBtrfs, Mount},
    runner::{BtrfsRunner, Inspection, Mounted},
};

impl BtrfsRunner for FakeBtrfs {
    fn mount_top(&mut self, fs: &FsUuid, at: &Path) -> Result<(), RunnerError> {
        self.step("mount_top", &format!("{fs} {}", at.display()))?;
        if !self.filesystems.contains(fs) {
            return Err(RunnerError::Failed);
        }
        if self.mounts.contains_key(at) {
            return Err(RunnerError::Busy);
        }
        self.mounts.insert(at.to_owned(), Mount::Top(fs.clone()));
        Ok(())
    }

    fn inspect(
        &mut self,
        top: &Path,
        fs: &FsUuid,
        subvolume: &SubvolumePath,
    ) -> Result<Inspection, RunnerError> {
        self.step("inspect", subvolume.as_str())?;
        if self.top_of(top)? != fs {
            return Err(RunnerError::Failed);
        }
        let fs = fs.clone();
        self.subvolumes
            .get(&(fs, subvolume.clone()))
            .cloned()
            .ok_or(RunnerError::Gone)
    }

    fn create(
        &mut self,
        top: &Path,
        fs: &FsUuid,
        subvolume: &SubvolumePath,
        source: &Pin,
        name: &SnapshotName,
    ) -> Result<SnapRef, RunnerError> {
        self.step(
            "create",
            &format!("{subvolume} {name}", name = name.as_str()),
        )?;
        if self.top_of(top)? != fs {
            return Err(RunnerError::Failed);
        }
        let live = self
            .subvolumes
            .get(&(fs.clone(), subvolume.clone()))
            .ok_or(RunnerError::Failed)?;
        if live.uuid != source.uuid {
            return Err(RunnerError::Failed);
        }
        if self
            .snapshots
            .iter()
            .any(|s| s.fs == *fs && s.name == *name)
        {
            return Err(RunnerError::Busy);
        }
        let parent = live.uuid.clone();
        let (id, uuid) = (self.next + 1, self.uuid());
        let made = SnapRef {
            fs: fs.clone(),
            name: name.clone(),
            id,
            uuid,
            parent,
        };
        self.snapshots.push(made.clone());
        Ok(made)
    }

    fn mount_snapshot(&mut self, top: &Path, snap: &SnapRef, at: &Path) -> Result<(), RunnerError> {
        self.step(
            "mount_snapshot",
            &format!("{} {}", snap.name.as_str(), at.display()),
        )?;
        self.top_of(top)?;
        if !self.snapshots.contains(snap) {
            return Err(RunnerError::Failed);
        }
        self.mounts
            .insert(at.to_owned(), Mount::Snapshot(snap.clone()));
        Ok(())
    }

    fn unmount(&mut self, at: &Path) -> Result<(), RunnerError> {
        self.step("unmount", &at.display().to_string())?;
        self.mounts.remove(at).map(drop).ok_or(RunnerError::Gone)
    }

    fn destroy(&mut self, top: &Path, snap: &SnapRef) -> Result<(), RunnerError> {
        self.step("destroy", snap.name.as_str())?;
        self.top_of(top)?;
        let at = self
            .snapshots
            .iter()
            .position(|s| s.fs == snap.fs && s.name == snap.name)
            .ok_or(RunnerError::Gone)?;
        if self.snapshots[at] != *snap {
            return Err(RunnerError::Failed);
        }
        if self
            .mounts
            .values()
            .any(|m| matches!(m, Mount::Snapshot(s) if s == snap))
        {
            return Err(RunnerError::Busy);
        }
        self.snapshots.remove(at);
        Ok(())
    }

    fn ours(&mut self, top: &Path, fs: &FsUuid) -> Result<Vec<SnapRef>, RunnerError> {
        self.step("ours", &fs.to_string())?;
        self.top_of(top)?;
        Ok(self
            .snapshots
            .iter()
            .filter(|s| s.fs == *fs)
            .cloned()
            .collect())
    }

    fn mounted(&mut self, run_dir: &Path) -> Result<Vec<Mounted>, RunnerError> {
        self.step("mounted", &run_dir.display().to_string())?;
        let mut found = Vec::new();
        for at in self.mounts.keys().filter(|at| at.parent() == Some(run_dir)) {
            let Some(name) = at.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let (id, top) = match name.strip_suffix("-top") {
                Some(id) => (id, true),
                None => (name, false),
            };
            if let Ok(run) = RunId::parse(id) {
                found.push(Mounted {
                    run,
                    top,
                    at: at.clone(),
                });
            }
        }
        Ok(found)
    }
}
