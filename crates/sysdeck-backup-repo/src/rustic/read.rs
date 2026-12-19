//! Reading a snapshot: the entries of a folder and the bytes of a file. The library's own
//! `restore` is never used; what is read here is verified blob by blob against its hash.

use super::{errors, hex};
use crate::{
    error::RepoError,
    id::{NodeId, SnapshotId},
    info::{EntryKind, Listing, TreeEntry},
    limits::{MAX_ENTRIES_PER_DIR, MAX_READ_BYTES},
    path::TreePath,
};
use rustic_core::{
    IndexedFullStatus, OpenStatus, Repository, TreeId,
    repofile::{Node, NodeType},
};
use sha2::{Digest, Sha256};
use std::fmt::Write;

enum Found {
    Folder(TreeId),
    Entry(Box<Node>),
}

/// The folder or entry at `path`, walking the trees one name at a time: a missing name is
/// `NotFound`, a tree that cannot be read is the repository's fault.
fn find(
    repo: &Repository<IndexedFullStatus>,
    tree: TreeId,
    path: &TreePath,
) -> Result<Found, RepoError> {
    let mut current = Found::Folder(tree);
    for name in path.components() {
        let Found::Folder(id) = current else {
            return Err(RepoError::NotFound);
        };
        let nodes = repo.get_tree(&id).map_err(errors::repository)?.nodes;
        let node = nodes
            .into_iter()
            .find(|n| n.name == name)
            .ok_or(RepoError::NotFound)?;
        current = match node.subtree {
            Some(sub) if matches!(node.node_type, NodeType::Dir) => Found::Folder(sub),
            _ => Found::Entry(Box::new(node)),
        };
    }
    Ok(current)
}

fn root_of(repo: &Repository<OpenStatus>, id: &SnapshotId) -> Result<TreeId, RepoError> {
    let all = repo.get_all_snapshots().map_err(errors::repository)?;
    let found = all.into_iter().find(|s| hex(&s.id) == id.as_str());
    found.map(|s| s.tree).ok_or(RepoError::NotFound)
}

pub(super) fn list_dir(
    repo: Repository<OpenStatus>,
    snapshot: &SnapshotId,
    dir: &TreePath,
) -> Result<Listing, RepoError> {
    let root = root_of(&repo, snapshot)?;
    let repo = repo.to_indexed().map_err(errors::repository)?;
    let Found::Folder(tree) = find(&repo, root, dir)? else {
        return Err(RepoError::NotFound);
    };
    let nodes = repo.get_tree(&tree).map_err(errors::repository)?.nodes;
    let mut listing = Listing::default();
    for node in nodes {
        if !TreePath::is_addressable(&node.name) {
            listing.hidden_names += 1;
        } else if listing.entries.len() == MAX_ENTRIES_PER_DIR {
            listing.truncated = true;
        } else {
            listing.entries.push(entry(&node)?);
        }
    }
    Ok(listing)
}

pub(super) fn read_file_at(
    repo: Repository<OpenStatus>,
    snapshot: &SnapshotId,
    file: &TreePath,
    offset: u64,
    len: usize,
) -> Result<Vec<u8>, RepoError> {
    if len > MAX_READ_BYTES {
        return Err(RepoError::TooMany);
    }
    let root = root_of(&repo, snapshot)?;
    let repo = repo.to_indexed().map_err(errors::repository)?;
    let Found::Entry(node) = find(&repo, root, file)? else {
        return Err(RepoError::NotFound);
    };
    if !matches!(node.node_type, NodeType::File) {
        return Err(RepoError::NotFound);
    }
    let open = repo.open_file(&node).map_err(errors::repository)?;
    let offset = usize::try_from(offset).unwrap_or(usize::MAX);
    let bytes = repo
        .read_file_at(&open, offset, len)
        .map_err(errors::repository)?;
    Ok(bytes.to_vec())
}

fn entry(node: &Node) -> Result<TreeEntry, RepoError> {
    let (kind, node_id) = match node.node_type {
        NodeType::File => (EntryKind::File, Some(content_id(node))),
        NodeType::Dir => (EntryKind::Folder, node.subtree.map(|t| hex(&t))),
        NodeType::Symlink { .. } => (EntryKind::Symlink, None),
        _ => (EntryKind::Special, None),
    };
    Ok(TreeEntry {
        name: node.name.clone(),
        kind,
        size: node.meta.size,
        node: node_id.map(|id| NodeId::new(&id)).transpose()?,
    })
}

/// A hash of the ids of the blobs a file is made of: the same content, the same id.
fn content_id(node: &Node) -> String {
    let mut hash = Sha256::new();
    for blob in node.content.iter().flatten() {
        hash.update(hex(blob).as_bytes());
    }
    hash.finalize().iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}
