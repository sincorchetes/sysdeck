//! Reading a snapshot: the entries of a folder and the bytes of a file. The library's own
//! `restore` is never used; what is read here is verified blob by blob against its hash.

use super::{errors, hex};
use crate::{
    error::RepoError,
    id::{NodeId, SnapshotId},
    info::{EntryKind, Listing, NodeInfo, NodeListing, TreeEntry},
    limits::{MAX_ENTRIES_PER_DIR, MAX_PATH_BYTES, MAX_READ_BYTES},
    path::TreePath,
};
use rustic_core::{
    IndexedFullStatus, OpenStatus, Repository, TreeId,
    repofile::{Node, NodeType},
};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::io::Write;

enum Found {
    /// A folder: its tree, and its own record (the top of the snapshot has none).
    Folder(TreeId, Option<Box<Node>>),
    Entry(Box<Node>),
}

/// The folder or entry at `path`, walking the trees one name at a time: a missing name is
/// `NotFound`, a tree that cannot be read is the repository's fault.
fn find(
    repo: &Repository<IndexedFullStatus>,
    tree: TreeId,
    path: &TreePath,
) -> Result<Found, RepoError> {
    let mut current = Found::Folder(tree, None);
    for name in path.components() {
        let Found::Folder(id, _) = current else {
            return Err(RepoError::NotFound);
        };
        let nodes = repo.get_tree(&id).map_err(errors::repository)?.nodes;
        let node = nodes
            .into_iter()
            .find(|n| n.name == name)
            .ok_or(RepoError::NotFound)?;
        current = match node.subtree {
            Some(sub) if matches!(node.node_type, NodeType::Dir) => {
                Found::Folder(sub, Some(Box::new(node)))
            }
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
    let Found::Folder(tree, _) = find(&repo, root, dir)? else {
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

/// What the record of the entry at `path` says: nothing of it is cleaned (see `NodeInfo`).
pub(super) fn node(
    repo: Repository<OpenStatus>,
    snapshot: &SnapshotId,
    path: &TreePath,
) -> Result<NodeInfo, RepoError> {
    let root = root_of(&repo, snapshot)?;
    let repo = repo.to_indexed().map_err(errors::repository)?;
    match find(&repo, root, path)? {
        Found::Folder(tree, Some(node)) => {
            let mut info = describe(&node)?;
            info.id = Some(NodeId::new(&hex(&tree))?);
            Ok(info)
        }
        // The top of a snapshot has no record of its own.
        Found::Folder(tree, None) => Ok(NodeInfo {
            kind: EntryKind::Folder,
            size: 0,
            mode: 0o700,
            uid: 0,
            gid: 0,
            mtime: None,
            link: None,
            id: Some(NodeId::new(&hex(&tree))?),
            xattrs: 0,
        }),
        Found::Entry(node) => describe(&node),
    }
}

fn describe(node: &Node) -> Result<NodeInfo, RepoError> {
    let kind = entry(node)?;
    let link = match &node.node_type {
        NodeType::Symlink {
            linktarget,
            linktarget_raw: None,
        } if linktarget.len() <= MAX_PATH_BYTES => Some(linktarget.clone()),
        _ => None,
    };
    // The id of the content of a file and of the tree of a folder; a link and a special file have none.
    let size = if kind.kind == EntryKind::File {
        node.meta.size
    } else {
        0
    };
    let id = match kind.kind {
        EntryKind::File | EntryKind::Folder => kind.node,
        EntryKind::Symlink | EntryKind::Special => None,
    };
    Ok(NodeInfo {
        kind: kind.kind,
        size,
        mode: posix_mode(node.meta.mode.unwrap_or(0)),
        uid: node.meta.uid.unwrap_or(0),
        gid: node.meta.gid.unwrap_or(0),
        mtime: node.meta.mtime.map(|t| t.as_second()),
        link,
        id,
        xattrs: u32::try_from(node.meta.extended_attributes.len()).unwrap_or(u32::MAX),
    })
}

/// The whole content of a file into `out`, one piece at a time, after checking that it is what was
/// confirmed. The repository is opened once for the whole file.
pub(super) fn copy_file(
    repo: Repository<OpenStatus>,
    snapshot: &SnapshotId,
    file: &TreePath,
    content: &NodeId,
    size: u64,
    out: &mut dyn Write,
) -> Result<u64, RepoError> {
    let root = root_of(&repo, snapshot)?;
    let repo = repo.to_indexed().map_err(errors::repository)?;
    let Found::Entry(node) = find(&repo, root, file)? else {
        return Err(RepoError::NotFound);
    };
    if !matches!(node.node_type, NodeType::File) {
        return Err(RepoError::NotFound);
    }
    if node.meta.size != size || content_id(&node) != content.as_str() {
        return Err(RepoError::Changed);
    }
    let open = repo.open_file(&node).map_err(errors::repository)?;
    let mut done: u64 = 0;
    while done < size {
        let want =
            usize::try_from((size - done).min(MAX_READ_BYTES as u64)).unwrap_or(MAX_READ_BYTES);
        let offset = usize::try_from(done).map_err(|_| RepoError::TooMany)?;
        let piece = repo
            .read_file_at(&open, offset, want)
            .map_err(errors::repository)?;
        if piece.len() != want {
            return Err(RepoError::Corrupt);
        }
        out.write_all(&piece).map_err(|_| RepoError::Io)?;
        done += want as u64;
    }
    Ok(done)
}

/// The mode of a record as the permission bits and the three special ones of POSIX. The library
/// (like restic, whose format it keeps) records the mode **as Go does**: the permissions in the low
/// nine bits and setuid, setgid and sticky as bits of their own far above them, so that masking the
/// value would lose them. Any other bit of the record (the type, a bit that Go does not use) is
/// dropped: what is written back is decided by the writer, and the type is the one of the entry.
fn posix_mode(go: u32) -> u32 {
    const SETUID: u32 = 1 << 23;
    const SETGID: u32 = 1 << 22;
    const STICKY: u32 = 1 << 20;
    let special = |bit: u32, posix: u32| if go & bit != 0 { posix } else { 0 };
    // The four fields do not share a bit: a sum is the union, and says it can be read as one.
    (go & 0o777) + special(SETUID, 0o4000) + special(SETGID, 0o2000) + special(STICKY, 0o1000)
}

/// `list_dir` with the record of each entry: the same cut, the same hidden names.
pub(super) fn list_nodes(
    repo: Repository<OpenStatus>,
    snapshot: &SnapshotId,
    dir: &TreePath,
) -> Result<NodeListing, RepoError> {
    let root = root_of(&repo, snapshot)?;
    let repo = repo.to_indexed().map_err(errors::repository)?;
    let Found::Folder(tree, _) = find(&repo, root, dir)? else {
        return Err(RepoError::NotFound);
    };
    let nodes = repo.get_tree(&tree).map_err(errors::repository)?.nodes;
    let mut listing = NodeListing::default();
    for node in nodes {
        if !TreePath::is_addressable(&node.name) {
            listing.hidden_names += 1;
        } else if listing.entries.len() == MAX_ENTRIES_PER_DIR {
            listing.truncated = true;
        } else {
            listing.entries.push((node.name.clone(), describe(&node)?));
        }
    }
    Ok(listing)
}
