//! Reading a snapshot of the fake: the entries of a folder, one entry, and the bytes of a file.

use std::collections::BTreeMap;
use std::io::Write;

use super::{FakeRepository, Stored, records::Record};
use crate::{
    error::RepoError,
    id::{NodeId, SnapshotId},
    info::{EntryKind, Listing, NodeInfo, NodeListing, TreeEntry},
    limits::{MAX_ENTRIES_PER_DIR, MAX_READ_BYTES},
    path::TreePath,
};

use super::keep::fingerprint;

/// What the fake says of a folder: nothing is recorded of it but its name.
fn folder() -> NodeInfo {
    NodeInfo {
        kind: EntryKind::Folder,
        size: 0,
        mode: 0o700,
        uid: 0,
        gid: 0,
        mtime: None,
        link: None,
        id: None,
        xattrs: 0,
    }
}

fn describe(record: &Record) -> NodeInfo {
    let file = record.kind == EntryKind::File;
    NodeInfo {
        kind: record.kind,
        size: if file { record.size() } else { 0 },
        mode: record.mode & 0o7777,
        uid: record.uid,
        gid: record.gid,
        mtime: Some(record.mtime),
        link: record.link.clone(),
        id: file.then(|| fingerprint(&record.data)),
        xattrs: record.xattrs,
    }
}

impl FakeRepository {
    pub(super) fn list(&self, snapshot: &SnapshotId, dir: &TreePath) -> Result<Listing, RepoError> {
        let stored = self.snapshot(snapshot)?;
        let prefix = if dir.as_str().is_empty() {
            String::new()
        } else {
            format!("{}/", dir.as_str())
        };
        let mut found: BTreeMap<&str, (EntryKind, u64, Option<NodeId>)> = BTreeMap::new();
        for (path, record) in stored.files.range(prefix.clone()..) {
            let Some(rest) = path.strip_prefix(&prefix) else {
                break;
            };
            match rest.split_once('/') {
                Some((name, _)) => {
                    let below = format!("{prefix}{name}/");
                    let id = tree_id(stored, &format!("{prefix}{name}"), &below);
                    found.insert(name, (EntryKind::Folder, 0, Some(id)))
                }
                None => {
                    let file = record.kind == EntryKind::File;
                    let size = if file { record.size() } else { 0 };
                    let id = match record.kind {
                        EntryKind::File => Some(fingerprint(&record.data)),
                        EntryKind::Folder => Some(tree_id(
                            stored,
                            &format!("{prefix}{rest}"),
                            &format!("{prefix}{rest}/"),
                        )),
                        _ => None,
                    };
                    found.insert(rest, (record.kind, size, id))
                }
            };
        }
        let record = stored.files.get(dir.as_str());
        let exists = !found.is_empty()
            || dir.as_str().is_empty()
            || record.is_some_and(|r| r.kind == EntryKind::Folder);
        if !exists {
            return Err(RepoError::NotFound);
        }
        let mut listing = Listing::default();
        for (name, (kind, size, node)) in found {
            if !self.unfiltered && !TreePath::is_addressable(name) {
                listing.hidden_names += 1;
            } else if listing.entries.len() == MAX_ENTRIES_PER_DIR {
                listing.truncated = true;
            } else {
                listing.entries.push(TreeEntry {
                    name: name.to_owned(),
                    kind,
                    size,
                    node,
                });
            }
        }
        Ok(listing)
    }

    pub(super) fn bytes_at(
        &self,
        snapshot: &SnapshotId,
        file: &TreePath,
        offset: u64,
        len: usize,
    ) -> Result<Vec<u8>, RepoError> {
        if len > MAX_READ_BYTES {
            return Err(RepoError::TooMany);
        }
        let record = self
            .snapshot(snapshot)?
            .files
            .get(file.as_str())
            .filter(|r| r.kind == EntryKind::File)
            .ok_or(RepoError::NotFound)?;
        let start = usize::try_from(offset)
            .unwrap_or(usize::MAX)
            .min(record.data.len());
        Ok(record.data[start..].iter().take(len).copied().collect())
    }

    pub(super) fn entry_at(
        &self,
        snapshot: &SnapshotId,
        path: &TreePath,
    ) -> Result<NodeInfo, RepoError> {
        Self::record_at(self.snapshot(snapshot)?, path.as_str())
    }

    /// The record at a path that is written as text, which need not be one that can be asked for.
    fn record_at(stored: &Stored, path: &str) -> Result<NodeInfo, RepoError> {
        let below = format!("{path}/");
        let is_folder = path.is_empty()
            || stored
                .files
                .range(below.clone()..)
                .next()
                .is_some_and(|(p, _)| p.starts_with(&below));
        let mut info = match stored.files.get(path) {
            Some(record) => describe(record),
            None if is_folder => folder(),
            None => return Err(RepoError::NotFound),
        };
        if info.kind == EntryKind::Folder {
            info.id = Some(tree_id(stored, path, &below));
        }
        Ok(info)
    }

    pub(super) fn copy_out(
        &self,
        snapshot: &SnapshotId,
        file: &TreePath,
        content: &NodeId,
        size: u64,
        out: &mut dyn Write,
    ) -> Result<u64, RepoError> {
        let record = self
            .snapshot(snapshot)?
            .files
            .get(file.as_str())
            .filter(|r| r.kind == EntryKind::File)
            .ok_or(RepoError::NotFound)?;
        if record.size() != size || fingerprint(&record.data) != *content {
            return Err(RepoError::Changed);
        }
        if record.data.len() as u64 != size {
            return Err(RepoError::Corrupt);
        }
        for piece in record.data.chunks(MAX_READ_BYTES) {
            out.write_all(piece).map_err(|_| RepoError::Io)?;
        }
        Ok(size)
    }
}

impl FakeRepository {
    pub(super) fn nodes(
        &self,
        snapshot: &SnapshotId,
        dir: &TreePath,
    ) -> Result<NodeListing, RepoError> {
        let listing = self.list(snapshot, dir)?;
        let mut out = NodeListing {
            truncated: listing.truncated,
            hidden_names: listing.hidden_names,
            ..NodeListing::default()
        };
        for entry in listing.entries {
            let path = match dir.as_str() {
                "" => entry.name.clone(),
                base => format!("{base}/{}", entry.name),
            };
            let node = Self::record_at(self.snapshot(snapshot)?, &path)?;
            out.entries.push((entry.name, node));
        }
        Ok(out)
    }
}

/// What stands for the id of the tree of a folder: a fingerprint of everything below it, so that it
/// changes when anything below it does, as the id of a tree does.
fn tree_id(stored: &Stored, path: &str, below: &str) -> NodeId {
    let mut seen = format!("{path}\0").into_bytes();
    let all = path.is_empty();
    for (name, record) in &stored.files {
        if all || name.starts_with(below) {
            seen.extend(format!("{name}\0{record:?}\0").bytes());
        }
    }
    fingerprint(&seen)
}
