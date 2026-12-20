//! Reading a snapshot of the fake: the entries of a folder, one entry, and the bytes of a file.

use std::collections::BTreeMap;
use std::io::Write;

use super::{FakeRepository, records::Record};
use crate::{
    error::RepoError,
    id::{NodeId, SnapshotId},
    info::{EntryKind, Listing, NodeInfo, TreeEntry},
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
        size: if file { record.data.len() as u64 } else { 0 },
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
                Some((name, _)) => found.insert(name, (EntryKind::Folder, 0, None)),
                None => {
                    let file = record.kind == EntryKind::File;
                    let size = if file { record.data.len() as u64 } else { 0 };
                    let id = file.then(|| fingerprint(&record.data));
                    found.insert(rest, (record.kind, size, id))
                }
            };
        }
        let exists = !found.is_empty() || dir.as_str().is_empty();
        if !exists {
            return Err(RepoError::NotFound);
        }
        let mut listing = Listing::default();
        for (name, (kind, size, node)) in found {
            if !TreePath::is_addressable(name) {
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
        let stored = self.snapshot(snapshot)?;
        if let Some(record) = stored.files.get(path.as_str()) {
            return Ok(describe(record));
        }
        let below = format!("{}/", path.as_str());
        let is_folder = path.as_str().is_empty()
            || stored
                .files
                .range(below.clone()..)
                .next()
                .is_some_and(|(p, _)| p.starts_with(&below));
        if is_folder {
            Ok(folder())
        } else {
            Err(RepoError::NotFound)
        }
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
        if record.data.len() as u64 != size || fingerprint(&record.data) != *content {
            return Err(RepoError::Changed);
        }
        for piece in record.data.chunks(MAX_READ_BYTES) {
            out.write_all(piece).map_err(|_| RepoError::Io)?;
        }
        Ok(size)
    }
}
