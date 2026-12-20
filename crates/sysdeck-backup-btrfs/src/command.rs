//! The runner that does each step with the commands of `argv` over a command layer. It acts only on
//! **what it has just read again**: a snapshot is one that is in our folder, with our exact name,
//! read-only, with the identity and the parent that were seen, and nothing else is ever deleted or
//! mounted by it. What it reads is the live file system and the table of mounts, and what it is told
//! is not believed.

use std::path::{Path, PathBuf};

use sysdeck_backup_snap::{FsUuid, RunId, RunnerError, SnapError, SnapshotName, SubvolumePath};

use crate::{
    Pin, SnapRef,
    argv::{Call, DIR, inside, ours},
    exec::{Exec, ExecError, Host, Output},
    parse::{self, Flags, Listed, mounts},
    runner::{BtrfsRunner, Inspection, Mounted},
};

pub struct CommandRunner<E, H> {
    exec: E,
    host: H,
}

impl<E: Exec, H: Host> CommandRunner<E, H> {
    pub fn new(exec: E, host: H) -> Self {
        Self { exec, host }
    }

    pub fn into_parts(self) -> (E, H) {
        (self.exec, self.host)
    }

    fn run(&mut self, call: Result<Call, SnapError>) -> Result<Output, RunnerError> {
        let call = call.map_err(|_| RunnerError::Failed)?;
        self.exec.run(&call).map_err(|error| match error {
            ExecError::TimedOut => RunnerError::TimedOut,
            ExecError::Spawn | ExecError::TooMuch => RunnerError::Failed,
        })
    }

    /// The output of a command that has to end well.
    pub(crate) fn must(&mut self, call: Result<Call, SnapError>) -> Result<String, RunnerError> {
        let output = self.run(call)?;
        if output.success {
            Ok(output.stdout)
        } else {
            Err(RunnerError::Failed)
        }
    }

    pub(crate) fn table(&mut self) -> Result<String, RunnerError> {
        self.host.mountinfo().map_err(|_| RunnerError::Failed)
    }

    fn all(&mut self, top: &Path) -> Result<Vec<Listed>, RunnerError> {
        let text = self.must(Call::list(top))?;
        parse::listing(&text).map_err(|_| RunnerError::Failed)
    }

    /// Whether anything of Btrfs is mounted at `at` (`None` if the table cannot say).
    fn mounted_at(&mut self, at: &Path) -> Option<bool> {
        let table = self.table().ok()?;
        let all = mounts(&table).ok()?;
        let at = at.to_str()?;
        Some(all.iter().any(|m| m.at == at))
    }

    /// The top level at `top` is the file system `fs`: what is acted on is what the caller says it
    /// is, and the list of root's is held to by the name of the file system, so that one that is
    /// not on it cannot be reached by saying another name.
    fn check_top(&mut self, top: &Path, fs: &FsUuid) -> Result<(), RunnerError> {
        let text = self.must(Call::fs_show(top))?;
        match parse::fs_uuid(&text) {
            Ok(found) if found == *fs => Ok(()),
            _ => Err(RunnerError::Failed),
        }
    }

    /// The snapshot as it is now, in our folder: `Gone` if it is not there, `Failed` if it is
    /// another one with the same name.
    fn confirm(&mut self, top: &Path, snap: &SnapRef) -> Result<(), RunnerError> {
        let wanted = format!("{DIR}/{}", snap.name.as_str());
        let live = self.all(top)?;
        match live.iter().find(|l| l.path == wanted) {
            None => Err(RunnerError::Gone),
            Some(l)
                if l.id != snap.id
                    || l.uuid != snap.uuid
                    || l.parent.as_ref() != Some(&snap.parent) =>
            {
                Err(RunnerError::Failed)
            }
            Some(_) => Ok(()),
        }
    }
}

impl<E: Exec, H: Host> BtrfsRunner for CommandRunner<E, H> {
    fn mount_top(&mut self, fs: &FsUuid, at: &Path) -> Result<(), RunnerError> {
        match self.mounted_at(at) {
            Some(false) => {}
            Some(true) => return Err(RunnerError::Busy),
            None => return Err(RunnerError::Failed),
        }
        self.refuse_if_mounted_read_only(fs)?;
        self.must(Call::mount_top(fs, at)).map(drop)
    }

    fn inspect(
        &mut self,
        top: &Path,
        fs: &FsUuid,
        subvolume: &SubvolumePath,
    ) -> Result<Inspection, RunnerError> {
        self.check_top(top, fs)?;
        let table = self.table()?;
        let top_text = top.to_str().ok_or(RunnerError::Failed)?;
        let here = mounts(&table).map_err(|_| RunnerError::Failed)?;
        let writable = here
            .iter()
            .find(|m| m.at == top_text && m.fs_type == "btrfs")
            .map(|m| m.options.split(',').any(|o| o == "rw"))
            .ok_or(RunnerError::Failed)?;
        let all = self.all(top)?;
        let found = all
            .iter()
            .find(|l| l.path == subvolume.as_str())
            .ok_or(RunnerError::Gone)?;
        let shown = self.must(Call::show(&inside(top, subvolume)))?;
        let shown = parse::show(&shown).map_err(|_| RunnerError::Failed)?;
        if shown.uuid != found.uuid || shown.id != found.id {
            return Err(RunnerError::Failed);
        }
        let below = format!("{subvolume}/");
        let nested = all.iter().filter(|l| l.path.starts_with(&below)).count();
        let used = self.must(Call::usage(top))?;
        let used = parse::usage(&used).map_err(|_| RunnerError::Failed)?;
        let run_dir = top
            .parent()
            .and_then(Path::to_str)
            .ok_or(RunnerError::Failed)?;
        let mounted_inside = parse::mounts_inside(&table, top_text, subvolume.as_str(), run_dir)
            .map_err(|_| RunnerError::Failed)?;
        Ok(Inspection {
            id: found.id,
            uuid: found.uuid.clone(),
            writable,
            missing: used.missing,
            free: used.free,
            unallocated: used.unallocated,
            metadata_free: used.metadata_free,
            nested: u32::try_from(nested).map_err(|_| RunnerError::Failed)?,
            mounted_inside,
        })
    }

    fn create(
        &mut self,
        top: &Path,
        fs: &FsUuid,
        subvolume: &SubvolumePath,
        source: &Pin,
        name: &SnapshotName,
    ) -> Result<SnapRef, RunnerError> {
        self.check_top(top, fs)?;
        let folder = top.join(DIR);
        let dest = ours(top, name);
        self.host
            .private_folder(&folder)
            .map_err(|_| RunnerError::Failed)?;
        // `btrfs` makes the snapshot **inside** a folder that is there: the name must be free.
        let before = self.all(top)?;
        let wanted = format!("{DIR}/{name}", name = name.as_str());
        if before.iter().any(|l| l.path == wanted) {
            return Err(RunnerError::Busy);
        }
        let live = before.iter().find(|l| l.path == subvolume.as_str());
        if live.map(|l| (&l.uuid, l.id)) != Some((&source.uuid, source.id)) {
            return Err(RunnerError::Failed);
        }
        self.must(Call::snapshot(&inside(top, subvolume), &dest))?;
        let shown = self.must(Call::show(&dest))?;
        let shown = parse::show(&shown).map_err(|_| RunnerError::Failed)?;
        let right = shown.path == wanted
            && shown.flags == Flags::ReadOnly
            && shown.parent.as_ref() == Some(&source.uuid)
            && shown.uuid != source.uuid;
        if !right {
            return Err(RunnerError::Failed);
        }
        Ok(SnapRef {
            fs: fs.clone(),
            name: name.clone(),
            id: shown.id,
            uuid: shown.uuid,
            parent: source.uuid.clone(),
        })
    }

    fn mount_snapshot(&mut self, top: &Path, snap: &SnapRef, at: &Path) -> Result<(), RunnerError> {
        let call = Call::mount_snapshot(&snap.fs, snap.id, at).map_err(|_| RunnerError::Failed)?;
        self.check_top(top, &snap.fs)?;
        self.confirm(top, snap)?;
        self.must(Ok(call))?;
        // What is mounted is what was asked for: the snapshot, read-only. Otherwise it is let go.
        let table = self.table()?;
        let at_text = at.to_str().ok_or(RunnerError::Failed)?;
        let wanted = format!("/{DIR}/{}", snap.name.as_str());
        let right = mounts(&table).is_ok_and(|all| {
            all.iter().any(|m| {
                m.at == at_text
                    && m.fs_type == "btrfs"
                    && m.root == wanted
                    && m.options.split(',').any(|o| o == "ro")
            })
        });
        if right {
            Ok(())
        } else {
            let _ = self.run(Call::unmount(at));
            Err(RunnerError::Failed)
        }
    }

    fn unmount(&mut self, at: &Path) -> Result<(), RunnerError> {
        let call = Call::unmount(at).map_err(|_| RunnerError::Failed)?;
        if self.mounted_at(at) == Some(false) {
            return Err(RunnerError::Gone);
        }
        if self.run(Ok(call))?.success {
            return Ok(());
        }
        match self.mounted_at(at) {
            Some(false) => Err(RunnerError::Gone),
            _ => Err(RunnerError::Busy),
        }
    }

    fn destroy(&mut self, top: &Path, snap: &SnapRef) -> Result<(), RunnerError> {
        self.check_top(top, &snap.fs)?;
        self.confirm(top, snap)?;
        let path = ours(top, &snap.name);
        let shown = self.must(Call::show(&path))?;
        let shown = parse::show(&shown).map_err(|_| RunnerError::Failed)?;
        if shown.flags != Flags::ReadOnly || shown.parent.as_ref() != Some(&snap.parent) {
            return Err(RunnerError::Failed);
        }
        if self.run(Call::delete(&path))?.success {
            return Ok(());
        }
        // A subvolume that is mounted somewhere is the one reason that is not a failure.
        let wanted = format!("/{DIR}/{}", snap.name.as_str());
        let table = self.table()?;
        let busy = mounts(&table).is_ok_and(|all| all.iter().any(|m| m.root == wanted));
        Err(if busy {
            RunnerError::Busy
        } else {
            RunnerError::Failed
        })
    }

    fn ours(&mut self, top: &Path, fs: &FsUuid) -> Result<Vec<SnapRef>, RunnerError> {
        self.check_top(top, fs)?;
        let prefix = format!("{DIR}/");
        let mut found = Vec::new();
        for l in self.all(top)? {
            let Some(name) = l.path.strip_prefix(&prefix) else {
                continue;
            };
            // Our shape and a parent that `btrfs` recorded: a folder or a subvolume that only has our
            // name is not ours.
            let (Ok(name), Some(parent)) = (SnapshotName::parse(name), l.parent) else {
                continue;
            };
            found.push(SnapRef {
                fs: fs.clone(),
                name,
                id: l.id,
                uuid: l.uuid,
                parent,
            });
        }
        Ok(found)
    }

    fn mounted(&mut self, run_dir: &Path) -> Result<Vec<Mounted>, RunnerError> {
        let table = self.table()?;
        let all = mounts(&table).map_err(|_| RunnerError::Failed)?;
        let mut found = Vec::new();
        for m in all.iter().filter(|m| m.fs_type == "btrfs") {
            let at = PathBuf::from(&m.at);
            if at.parent() != Some(run_dir) {
                continue;
            }
            let Some(name) = at.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let (id, top) = match name.strip_suffix("-top") {
                Some(id) => (id, true),
                None => (name, false),
            };
            if let Ok(run) = RunId::parse(id) {
                found.push(Mounted { run, top, at });
            }
        }
        Ok(found)
    }
}
