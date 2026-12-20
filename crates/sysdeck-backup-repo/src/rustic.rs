//! The [`Repository`] on `rustic_core`, for a repository in a local folder (a remote disk is
//! reached through a mounted path). This is the only module that names the library.
//!
//! What it never does: read a config file or an environment variable (the library reads none),
//! use the cache (`no_cache`), run a command (`password_command`, hooks and the like are never
//! set), take the password from anywhere but memory, or call the library's own `restore`
//! (`tests/no_restore.rs` pins that: its writer follows symlinks, makes device nodes and
//! applies setuid modes, `docs/design/backups.md`, "Restore"). **Accepted limit:** the library
//! keeps the password and the master key in plain memory and does not wipe them; the only
//! mitigation is that the process holding them is short-lived and alone in its unit.
//!
//! Each operation opens the repository again (one key derivation), so that what it reads and
//! checks is the live state and not what was true when this value was made.

mod backup;
mod errors;
mod guard;
mod heard;
mod leftovers;
mod lost;
mod noted;
mod read;
mod retention;
mod settle;
#[cfg(test)]
mod tests;

use crate::{
    SnapshotId,
    error::RepoError,
    id::{NodeId, RepoId},
    incomplete::{Pruned, Settled},
    info::{CheckReport, CheckScope, Listing, NodeInfo, NodeListing, SnapshotInfo},
    password::Password,
    path::{RepoPath, TreePath},
    repository::Repository,
    retention::{Forgotten, KeepPolicy, Planned, RepoPin, Retention, RetentionPlan},
    spec::BackupSpec,
};
use rustic_backend::BackendOptions;
use rustic_core::{
    ConfigOptions, Credentials, KeyOptions, OpenStatus, Repository as Rustic, RepositoryOptions,
};
use std::{fs, io::Write, os::unix::fs::DirBuilderExt};
use zeroize::Zeroizing;

pub struct RusticRepository {
    path: RepoPath,
    password: Zeroizing<String>,
    id: RepoId,
    left: Option<SnapshotId>,
}

impl RusticRepository {
    /// Makes a repository in `path`: a folder that does not exist (its parent must) or is
    /// empty, made `0700`. Writes the marker file that retention checks.
    pub fn init(path: &RepoPath, password: &Password) -> Result<Self, RepoError> {
        make_folder(path)?;
        let backends = backends(path)?;
        let opened = Rustic::new(&options(), &backends)
            .map_err(errors::reaching)?
            .init(
                &credentials(password.expose()),
                &KeyOptions::default(),
                &ConfigOptions::default(),
            )
            .map_err(errors::reaching)?;
        let id = repo_id(&opened)?;
        guard::write_marker(path, &id)?;
        Ok(Self::new(path, password, id))
    }

    /// Opens an existing repository; a wrong password is `WrongPassword`, a folder with no
    /// config is `NotARepository`.
    pub fn open(path: &RepoPath, password: &Password) -> Result<Self, RepoError> {
        let opened = open_repository(path, password.expose())?;
        Ok(Self::new(path, password, repo_id(&opened)?))
    }

    /// Writes the marker of a repository made by another tool (restic), so that retention may
    /// run on it. The caller chooses to trust it; nothing is checked beyond opening it.
    pub fn adopt(&self) -> Result<(), RepoError> {
        guard::write_marker(&self.path, &self.id)
    }

    fn new(path: &RepoPath, password: &Password, id: RepoId) -> Self {
        Self {
            path: path.clone(),
            password: Zeroizing::new(password.expose().to_owned()),
            id,
            left: None,
        }
    }

    /// The snapshot of a backup that lost something and could not be forgotten (it is still in
    /// the repository), for the maintenance that removes it.
    pub fn unforgotten_snapshot(&self) -> Option<&SnapshotId> {
        self.left.as_ref()
    }

    fn open_now(&self) -> Result<Rustic<OpenStatus>, RepoError> {
        open_repository(&self.path, &self.password)
    }
}

/// The folder of a new repository: made `0700`, or already there and empty.
fn make_folder(path: &RepoPath) -> Result<(), RepoError> {
    match fs::read_dir(path.as_path()) {
        Ok(mut entries) => match entries.next() {
            None => Ok(()),
            Some(_) => Err(RepoError::AlreadyExists),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => fs::DirBuilder::new()
            .mode(0o700)
            .create(path.as_path())
            .map_err(errors::io),
        Err(_) => Err(RepoError::Io),
    }
}

fn options() -> RepositoryOptions {
    RepositoryOptions::default().no_cache(true)
}

fn credentials(password: &str) -> Credentials {
    Credentials::password(password)
}

fn backends(path: &RepoPath) -> Result<rustic_core::RepositoryBackends, RepoError> {
    // `local:` so that a colon in the path is not taken for the name of a backend.
    BackendOptions::default()
        .repository(format!("local:{}", path.as_str()))
        .to_backends()
        .map_err(errors::reaching)
}

fn open_repository(path: &RepoPath, password: &str) -> Result<Rustic<OpenStatus>, RepoError> {
    let folder = fs::metadata(path.as_path()).map_err(|_| RepoError::Unavailable)?;
    if !folder.is_dir() || !guard::file(path, "config").is_file() {
        return Err(RepoError::NotARepository);
    }
    Rustic::new(&options(), &backends(path)?)
        .map_err(errors::reaching)?
        .open(&credentials(password))
        .map_err(errors::repository)
}

fn repo_id(opened: &Rustic<OpenStatus>) -> Result<RepoId, RepoError> {
    RepoId::new(&hex(&opened.config().id))
}

/// The full hex of an id of the library. Its `Display` prints only the first 8 digits, which
/// would pin nothing, so no id is ever turned into text with `to_string`.
fn hex(id: &impl std::ops::Deref<Target = rustic_core::Id>) -> String {
    (**id).to_hex().as_str().to_owned()
}

impl RusticRepository {
    /// Holds the repository shared for one operation: a backup, a check or a read does not stop
    /// another of them, and none runs while a retention run deletes. Never waits: `Busy`.
    fn shared(&self) -> Result<guard::Hold, RepoError> {
        guard::Hold::take(&self.path, guard::Mode::Shared)?.ok_or(RepoError::Busy)
    }
}

impl Repository for RusticRepository {
    fn pin(&self) -> RepoPin {
        // The device is read live; a folder that cannot be reached has the device 0, which
        // is never the pinned one.
        RepoPin {
            id: self.id.clone(),
            device: guard::device(&self.path).unwrap_or(0),
        }
    }

    fn backup(&mut self, spec: &BackupSpec) -> Result<SnapshotInfo, RepoError> {
        lost::backup(self, spec)
    }

    fn snapshots(&self) -> Result<Vec<SnapshotInfo>, RepoError> {
        let _held = self.shared()?;
        backup::all(&self.open_now()?)
    }

    fn forget(&mut self, id: &SnapshotId, pin: &RepoPin) -> Result<Forgotten, RepoError> {
        retention::forget(self, id, pin)
    }

    fn incomplete(&self) -> Result<Vec<SnapshotId>, RepoError> {
        noted::read(&self.path)
    }

    fn settle_incomplete(&mut self, pin: &RepoPin) -> Result<Settled, RepoError> {
        settle::settle(self, pin)
    }

    fn prune(&mut self, pin: &RepoPin) -> Result<Pruned, RepoError> {
        retention::prune(self, pin)
    }

    fn plan_retention(&self, policy: &KeepPolicy, pin: &RepoPin) -> Result<Planned, RepoError> {
        retention::plan(self, policy, pin)
    }

    fn apply_retention(&mut self, plan: &RetentionPlan) -> Result<Retention, RepoError> {
        retention::apply(self, plan)
    }

    fn check(&self, scope: CheckScope) -> Result<CheckReport, RepoError> {
        let _held = self.shared()?;
        retention::check(&self.open_now()?, scope)
    }

    fn list_dir(&self, snapshot: &SnapshotId, dir: &TreePath) -> Result<Listing, RepoError> {
        let _held = self.shared()?;
        read::list_dir(self.open_now()?, snapshot, dir)
    }

    fn read_file_at(
        &self,
        snapshot: &SnapshotId,
        file: &TreePath,
        offset: u64,
        len: usize,
    ) -> Result<Vec<u8>, RepoError> {
        let _held = self.shared()?;
        read::read_file_at(self.open_now()?, snapshot, file, offset, len)
    }

    fn node(&self, snapshot: &SnapshotId, path: &TreePath) -> Result<NodeInfo, RepoError> {
        let _held = self.shared()?;
        read::node(self.open_now()?, snapshot, path)
    }

    fn list_nodes(&self, snapshot: &SnapshotId, dir: &TreePath) -> Result<NodeListing, RepoError> {
        let _held = self.shared()?;
        read::list_nodes(self.open_now()?, snapshot, dir)
    }

    fn copy_file(
        &self,
        snapshot: &SnapshotId,
        file: &TreePath,
        content: &NodeId,
        size: u64,
        out: &mut dyn Write,
    ) -> Result<u64, RepoError> {
        // Shared for the whole file: no prune takes what is being read.
        let _held = self.shared()?;
        read::copy_file(self.open_now()?, snapshot, file, content, size, out)
    }

    fn add_key(&mut self, new: &Password) -> Result<(), RepoError> {
        let _held = self.shared()?;
        self.open_now()?
            .add_key(new.expose(), &KeyOptions::default())
            .map(|_| ())
            .map_err(errors::repository)
    }
}
