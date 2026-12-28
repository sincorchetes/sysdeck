//! Everything that can be checked without writing, checked first: the tree that will be written is
//! read whole (at most `Limits::entries` of it) and every limit is passed or the restore stops with
//! nothing on the disk.

use std::collections::HashSet;

use sysdeck_backup_repo::{EntryKind, NodeId, NodeInfo, Repository, SnapshotId, TreePath};

use crate::{error::RestoreError, limits::Limits};

pub(crate) struct Node {
    pub name: String,
    pub path: TreePath,
    pub info: NodeInfo,
    pub children: Vec<Node>,
}

pub(crate) struct Plan {
    pub root: Node,
    pub entries: usize,
    /// Bytes of all the files together.
    pub bytes: u64,
    pub names_refused: u64,
}

/// One component: not empty, within the limit, no `/`, no `\`, no NUL, and not `.` or `..`.
pub(crate) fn plain_name(name: &str, limit: usize) -> bool {
    !name.is_empty()
        && name.len() <= limit
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', '\0'])
}

struct Walk<'a, R> {
    repo: &'a R,
    snapshot: &'a SnapshotId,
    limits: &'a Limits,
    entries: usize,
    bytes: u64,
    link_bytes: usize,
    refused: u64,
}

pub(crate) fn build<R: Repository>(
    repo: &R,
    snapshot: &SnapshotId,
    path: &TreePath,
    expect: &NodeId,
    limits: &Limits,
) -> Result<Plan, RestoreError> {
    let info = repo.node(snapshot, path)?;
    if info.id.as_ref() != Some(expect) {
        return Err(RestoreError::Changed);
    }
    let name = path.components().last().unwrap_or("restored").to_owned();
    if !plain_name(&name, limits.name) {
        return Err(RestoreError::NotFound);
    }
    let mut walk = Walk {
        repo,
        snapshot,
        limits,
        entries: 1,
        bytes: 0,
        link_bytes: 0,
        refused: 0,
    };
    let mut root = Node {
        name,
        path: path.clone(),
        info,
        children: Vec::new(),
    };
    walk.account(&root.info)?;
    walk.fill(&mut root, 1)?;
    Ok(Plan {
        root,
        entries: walk.entries,
        bytes: walk.bytes,
        names_refused: walk.refused,
    })
}

impl<R: Repository> Walk<'_, R> {
    /// What one record adds to the totals.
    fn account(&mut self, info: &NodeInfo) -> Result<(), RestoreError> {
        // `size` is the bytes of a file and 0 for anything else: the repository layer says so.
        self.bytes = self.bytes.saturating_add(info.size);
        if let Some(link) = &info.link {
            self.link_bytes = self.link_bytes.saturating_add(link.len());
            if self.link_bytes > self.limits.link_bytes {
                return Err(RestoreError::TooMany);
            }
        }
        Ok(())
    }

    /// The children of a folder, and theirs, in the order the repository gives them. `depth` is the
    /// number of levels of the folder that is filled, the one written into being level 0.
    fn fill(&mut self, folder: &mut Node, depth: usize) -> Result<(), RestoreError> {
        if folder.info.kind != EntryKind::Folder {
            return Ok(());
        }
        if depth > self.limits.depth {
            return Err(RestoreError::TooDeep);
        }
        let listing = self.repo.list_nodes(self.snapshot, &folder.path)?;
        if listing.truncated {
            return Err(RestoreError::TooMany);
        }
        let deeper = depth.checked_add(1).ok_or(RestoreError::TooDeep)?;
        self.refused = self.refused.saturating_add(u64::from(listing.hidden_names));
        let mut seen = HashSet::new();
        for (name, info) in listing.entries {
            if !plain_name(&name, self.limits.name) {
                self.refused = self.refused.saturating_add(1);
                continue;
            }
            if !seen.insert(name.clone()) {
                return Err(RestoreError::Duplicate);
            }
            self.entries = self.entries.checked_add(1).ok_or(RestoreError::TooMany)?;
            if self.entries > self.limits.entries {
                return Err(RestoreError::TooMany);
            }
            self.account(&info)?;
            let path = folder.path.join(&name)?;
            let mut child = Node {
                name,
                path,
                info,
                children: Vec::new(),
            };
            self.fill(&mut child, deeper)?;
            folder.children.push(child);
        }
        Ok(())
    }
}
