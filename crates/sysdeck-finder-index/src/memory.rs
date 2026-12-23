//! A file system that is in memory, to try the walk with cases that a disk makes hard: another file
//! system in the middle of the tree, a directory that cannot be read, names that are not text, links.
//! Paths are absolute, as the real one is asked for them.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use crate::fs::{Filesystem, Found, Listing};
use crate::model::Kind;

#[derive(Debug, Clone)]
enum Node {
    Directory {
        device: u64,
        readable: bool,
        broken_entries: usize,
    },
    File,
    Link,
}

#[derive(Debug, Clone)]
pub struct MemoryFilesystem {
    nodes: BTreeMap<PathBuf, Node>,
    /// The paths whose file system cannot be asked about.
    no_device: Vec<PathBuf>,
}

impl MemoryFilesystem {
    /// A file system with a directory at `root`, on the file system number 1.
    pub fn new(root: &str) -> Self {
        let mut nodes = BTreeMap::new();
        nodes.insert(PathBuf::from(root), directory(1));
        Self {
            nodes,
            no_device: Vec::new(),
        }
    }

    /// A directory, and those above it that are not there yet; it is on the same file system as its
    /// parent.
    #[must_use]
    pub fn directory(mut self, path: &str) -> Self {
        let device = self.device_above(Path::new(path));
        self.make_parents(Path::new(path));
        self.nodes.insert(PathBuf::from(path), directory(device));
        self
    }

    #[must_use]
    pub fn file(mut self, path: &str) -> Self {
        self.make_parents(Path::new(path));
        self.nodes.insert(PathBuf::from(path), Node::File);
        self
    }

    /// A file whose name is these bytes, in the directory `parent`: they may not be text.
    #[must_use]
    pub fn file_named(mut self, parent: &str, name: &[u8]) -> Self {
        self.make_parents(&Path::new(parent).join("x"));
        self.nodes
            .insert(Path::new(parent).join(OsStr::from_bytes(name)), Node::File);
        self
    }

    /// A link: it is listed, and it is not followed.
    #[must_use]
    pub fn link(mut self, path: &str) -> Self {
        self.make_parents(Path::new(path));
        self.nodes.insert(PathBuf::from(path), Node::Link);
        self
    }

    /// A directory on another file system, number `device`, as a mount is.
    #[must_use]
    pub fn mount(mut self, path: &str, device: u64) -> Self {
        self.make_parents(Path::new(path));
        self.nodes.insert(PathBuf::from(path), directory(device));
        self
    }

    /// A directory that cannot be read (permission denied).
    #[must_use]
    pub fn unreadable(mut self, path: &str) -> Self {
        self = self.directory(path);
        if let Some(Node::Directory { readable, .. }) = self.nodes.get_mut(Path::new(path)) {
            *readable = false;
        }
        self
    }

    /// A directory in which `count` names cannot be given, as an error in the middle of reading it.
    #[must_use]
    pub fn with_broken_entries(mut self, path: &str, count: usize) -> Self {
        self = self.directory(path);
        if let Some(Node::Directory { broken_entries, .. }) = self.nodes.get_mut(Path::new(path)) {
            *broken_entries = count;
        }
        self
    }

    /// A path of which the number of the file system cannot be asked.
    #[must_use]
    pub fn without_device(mut self, path: &str) -> Self {
        self.no_device.push(PathBuf::from(path));
        self
    }

    fn device_above(&self, path: &Path) -> u64 {
        path.ancestors()
            .skip(1)
            .find_map(|above| match self.nodes.get(above) {
                Some(Node::Directory { device, .. }) => Some(*device),
                _ => None,
            })
            .unwrap_or(1)
    }

    fn make_parents(&mut self, path: &Path) {
        for above in path.ancestors().skip(1).filter(|a| a.parent().is_some()) {
            if !self.nodes.contains_key(above) {
                let device = self.device_above(above);
                self.nodes.insert(above.to_path_buf(), directory(device));
            }
        }
    }
}

fn directory(device: u64) -> Node {
    Node::Directory {
        device,
        readable: true,
        broken_entries: 0,
    }
}

impl Filesystem for MemoryFilesystem {
    fn entries(&self, directory: &Path, limit: usize) -> io::Result<Listing> {
        let (readable, broken) = match self.nodes.get(directory) {
            Some(Node::Directory {
                readable,
                broken_entries,
                ..
            }) => (*readable, *broken_entries),
            Some(_) => return Err(io::Error::from(io::ErrorKind::NotADirectory)),
            None => return Err(io::Error::from(io::ErrorKind::NotFound)),
        };
        if !readable {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        let mut listing = Listing {
            unreadable: broken,
            ..Listing::default()
        };
        for (path, node) in &self.nodes {
            if path.parent() != Some(directory) {
                continue;
            }
            if listing.found.len() == limit {
                listing.cut = true;
                break;
            }
            let kind = match node {
                Node::Directory { .. } => Kind::Directory,
                Node::File => Kind::File,
                Node::Link => Kind::Other,
            };
            listing.found.push(Found {
                name: path.file_name().unwrap_or_default().to_owned(),
                kind,
            });
        }
        Ok(listing)
    }

    fn device(&self, path: &Path) -> io::Result<u64> {
        if self.no_device.iter().any(|p| p == path) {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        match self.nodes.get(path) {
            Some(Node::Directory { device, .. }) => Ok(*device),
            Some(_) => Ok(self.device_above(path)),
            None => Err(io::Error::from(io::ErrorKind::NotFound)),
        }
    }
}

#[cfg(test)]
mod tests;
