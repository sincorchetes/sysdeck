//! `setup`: a key that is never a file, a repository made with it, and the recovery key.

use sysdeck_backup_capture::make_repository_with;
use sysdeck_backup_key::{RandomSource, Sealer, system_key};
use sysdeck_backup_repo::{RepoId, RusticRepository};

use crate::{
    console::Console,
    error::Error,
    layout::Layout,
    recovery,
    seal::{credential_name, exists, password, pinned, seal_and_check},
};

/// What was done, to be said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    /// How the key is sealed: `tpm2 pcrs=7`, `host+tpm2 pcrs=7` or `host`.
    pub sealing: String,
    pub repository: RepoId,
}

/// Steps in an order that can be interrupted and run again: the key is made and **sealed and
/// opened again before a repository depends on it**; the repository is made with it (or opened with
/// it if it is there); the pin is written; the recovery key is made, added, shown and asked back.
/// A confirmed repository is never set up again.
pub fn setup(
    layout: &Layout,
    sealer: &mut impl Sealer,
    random: &mut impl RandomSource,
    console: &mut impl Console,
    now: u64,
) -> Result<Done, Error> {
    let paths = &layout.paths;
    if exists(&paths.recovery) {
        return Err(Error::Exists("the record of the recovery key"));
    }
    let folder = sysdeck_backup_capture::repository_folder(paths)
        .ok_or(Error::Unready(sysdeck_backup_capture::Unready::Repository))?;
    let name = credential_name()?;
    let key = if exists(&layout.credential) {
        sealer.unseal(&name, &layout.credential)?
    } else {
        system_key(random)?
    };
    let sealing = seal_and_check(layout, sealer, &key)?;
    let word = password(&key)?;
    let id = if folder.as_path().join("config").is_file() {
        let found = RusticRepository::open(&folder, &word)?;
        pinned(layout, &found)?
    } else {
        make_repository_with(paths, &word, layout.owner)?
    };
    let mut repo = RusticRepository::open(&folder, &word)?;
    recovery::confirm(layout, &mut repo, &folder, &id, random, console, now)?;
    recovery::hand_over(layout, &folder)?;
    Ok(Done {
        sealing,
        repository: id,
    })
}
