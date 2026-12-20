//! Backing up a folder and listing the snapshots.

use super::{errors, hex};
use crate::{
    error::RepoError,
    id::SnapshotId,
    info::SnapshotInfo,
    limits::{MAX_PATHS_PER_SNAPSHOT, MAX_SNAPSHOTS},
    spec::BackupSpec,
    text::sanitize,
};
use rustic_core::{
    BackupOptions, Excludes, LocalSourceFilterOptions, OpenStatus, PathList, Repository,
    SnapshotOptions, repofile::SnapshotFile,
};
use std::{
    fs,
    io::{ErrorKind, Read},
    path::PathBuf,
};

/// What the snapshot records as the command that made it (the library would write our argv).
const COMMAND: &str = "sysdeck-backup";

pub(super) fn run(
    repo: Repository<OpenStatus>,
    spec: &BackupSpec,
) -> Result<SnapshotInfo, RepoError> {
    let root = fs::metadata(spec.root().as_path()).map_err(|e| match e.kind() {
        ErrorKind::PermissionDenied => RepoError::Denied,
        _ => RepoError::NotFound,
    })?;
    if !root.is_dir() {
        return Err(RepoError::InvalidInput("the source is not a folder"));
    }
    let options = BackupOptions::default()
        .as_path(Some(PathBuf::from(spec.recorded_path().as_str())))
        .excludes(excludes(spec))
        .ignore_filter_opts(
            LocalSourceFilterOptions::default().one_file_system(spec.one_file_system()),
        );
    let snapshot = SnapshotOptions::default()
        .host(Some(host()))
        .command(Some(COMMAND.to_owned()))
        .to_snapshot()
        .map_err(errors::reaching)?;
    let source = PathList::from_string(spec.root().as_str()).map_err(errors::reaching)?;
    let indexed = repo.to_indexed_ids().map_err(errors::repository)?;
    let saved = indexed
        .backup(&options, &source, snapshot)
        .map_err(errors::reaching)?;
    info(&saved)
}

/// The patterns as the library wants them: the library's globs are inclusions, `!` makes one
/// an exclusion. The library matches a glob against the whole path of the file, so a pattern that
/// starts with `/` (anchored at the root of the source, `/tmp` is the `tmp` of the root) is put
/// after the root, whose own characters are escaped so that they are never a glob.
fn excludes(spec: &BackupSpec) -> Excludes {
    let root = escaped(spec.root().as_str().trim_end_matches('/'));
    let globs: Vec<String> = spec
        .excludes()
        .iter()
        .map(|p| {
            let text = p.as_str();
            if text.starts_with('/') {
                format!("!{root}{text}")
            } else {
                format!("!{text}")
            }
        })
        .collect();
    Excludes::default().globs(globs)
}

fn escaped(path: &str) -> String {
    path.chars()
        .flat_map(|c| {
            let special = matches!(c, '\\' | '*' | '?' | '[' | ']' | '{' | '}');
            special.then_some('\\').into_iter().chain(Some(c))
        })
        .collect()
}

/// The name of the machine, read from the kernel: bounded and cleaned.
fn host() -> String {
    let mut name = String::new();
    let read = fs::File::open("/proc/sys/kernel/hostname")
        .and_then(|f| f.take(256).read_to_string(&mut name));
    match read {
        Ok(_) if !name.trim().is_empty() => sanitize(name.trim()),
        _ => "unknown".to_owned(),
    }
}

pub(super) fn all(repo: &Repository<OpenStatus>) -> Result<Vec<SnapshotInfo>, RepoError> {
    let found = repo.get_all_snapshots().map_err(errors::repository)?;
    if found.len() > MAX_SNAPSHOTS {
        return Err(RepoError::TooMany);
    }
    let mut infos = found.iter().map(info).collect::<Result<Vec<_>, _>>()?;
    infos.sort_by(|a, b| (a.time, &a.id).cmp(&(b.time, &b.id)));
    Ok(infos)
}

pub(super) fn info(snapshot: &SnapshotFile) -> Result<SnapshotInfo, RepoError> {
    Ok(SnapshotInfo {
        id: SnapshotId::new(&hex(&snapshot.id))?,
        time: snapshot.time.timestamp().as_second(),
        host: sanitize(&snapshot.hostname),
        paths: (&snapshot.paths)
            .into_iter()
            .take(MAX_PATHS_PER_SNAPSHOT)
            .map(|p| sanitize(p))
            .collect(),
    })
}
