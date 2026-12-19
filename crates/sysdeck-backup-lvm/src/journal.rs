//! The journal in files: `<dir>/<run id>.state`, three lines at most, written atomically. It only
//! says where a run meant to look; nothing acts on a name read from it, so a forged file costs
//! the sweep one look. What is read is bounded and checked against the types, and an entry that
//! does not fit (a name that is not one, a snapshot of another run, a mount point that is not the
//! run's own) is skipped, never trusted.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use sysdeck_backup_snap::{
    Journal, LvmName, MAX_JOURNALS, Owned, RunId, RunnerError, SnapshotName,
};

use crate::files;

const SUFFIX: &str = "state";
const MAX_BYTES: u64 = 4096;

pub struct FileJournal {
    dir: PathBuf,
    mount_root: PathBuf,
}

impl FileJournal {
    pub fn new(dir: &Path, mount_root: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
            mount_root: mount_root.to_path_buf(),
        }
    }

    fn entry(&self, run: RunId) -> Option<Owned> {
        let mut text = String::new();
        files::open(&files::run_file(&self.dir, run, SUFFIX), false)
            .ok()?
            .take(MAX_BYTES)
            .read_to_string(&mut text)
            .ok()?;
        parse(&text, run, &self.mount_root)
    }
}

impl FileJournal {
    /// A file with a valid name that says nothing we can read is junk: nothing trusts it, and
    /// leaving it would only crowd the entries that matter out of the bounded list.
    fn entry_or_remove(&self, run: RunId) -> Option<(RunId, Owned)> {
        let found = self.entry(run).map(|owned| (run, owned));
        if found.is_none() {
            let _ = fs::remove_file(files::run_file(&self.dir, run, SUFFIX));
        }
        found
    }
}

fn render(owned: &Owned) -> String {
    let mut text = format!("vg={}\nsnapshot={}\n", owned.vg, owned.snapshot);
    if let Some(mount) = &owned.mount {
        text.push_str(&format!("mount={}\n", mount.display()));
    }
    text
}

fn parse(text: &str, run: RunId, mount_root: &Path) -> Option<Owned> {
    let (mut vg, mut snapshot, mut mount) = (None, None, None);
    for line in text.lines() {
        let (key, value) = line.split_once('=')?;
        match key {
            "vg" if vg.is_none() => vg = Some(LvmName::new(value).ok()?),
            "snapshot" if snapshot.is_none() => snapshot = Some(SnapshotName::parse(value).ok()?),
            "mount" if mount.is_none() => mount = Some(PathBuf::from(value)),
            _ => return None,
        }
    }
    let snapshot = snapshot.filter(|name| name.run() == run)?;
    let own = mount_root.join(run.to_string());
    let mount = match mount {
        Some(at) if at == own => Some(at),
        Some(_) => return None,
        None => None,
    };
    Some(Owned {
        vg: vg?,
        snapshot,
        mount,
    })
}

fn run_of(name: &str) -> Option<RunId> {
    RunId::parse(name.strip_suffix(".state")?).ok()
}

impl Journal for FileJournal {
    fn record(&mut self, run: RunId, owned: &Owned) -> Result<(), RunnerError> {
        let target = files::run_file(&self.dir, run, SUFFIX);
        let staging = files::run_file(&self.dir, run, "state.new");
        let _ = fs::remove_file(&staging);
        let mut file = files::open(&staging, true).map_err(|_| RunnerError::Failed)?;
        file.write_all(render(owned).as_bytes())
            .and_then(|()| file.sync_all())
            .map_err(|_| RunnerError::Failed)?;
        fs::rename(&staging, &target).map_err(|_| RunnerError::Failed)
    }

    fn clear(&mut self, run: RunId) -> Result<(), RunnerError> {
        match fs::remove_file(files::run_file(&self.dir, run, SUFFIX)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(RunnerError::Failed),
        }
    }

    fn list(&mut self) -> Result<Vec<(RunId, Owned)>, RunnerError> {
        let entries = fs::read_dir(&self.dir).map_err(|_| RunnerError::Failed)?;
        let runs = entries
            .filter_map(Result::ok)
            .filter_map(|entry| run_of(entry.file_name().to_str()?))
            .take(MAX_JOURNALS + 1);
        Ok(runs.filter_map(|run| self.entry_or_remove(run)).collect())
    }
}
