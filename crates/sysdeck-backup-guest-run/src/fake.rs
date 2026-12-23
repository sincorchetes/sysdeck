//! A machine of its own for the tests of this crate and of those that come after: its files, its
//! mount table and its devices are what the test says.

use std::collections::{HashMap, HashSet};

use crate::host::{Dev, Host, HostError, Identity, Kind};

#[derive(Debug, Default, Clone)]
pub struct FakeHost {
    paths: HashMap<String, Identity>,
    mountinfo: Option<String>,
    slaves: HashMap<Dev, Vec<Dev>>,
    unreadable: HashSet<Dev>,
}

impl FakeHost {
    pub fn new() -> Self {
        Self::default()
    }

    /// A path that leads to a regular file on the file system `dev`.
    pub fn file(mut self, path: &str, dev: Dev) -> Self {
        self.paths.insert(
            path.to_owned(),
            Identity {
                kind: Kind::Regular,
                dev,
                rdev: Dev::new(0, 0),
            },
        );
        self
    }

    /// A path that leads to the block device `rdev`.
    pub fn block(mut self, path: &str, rdev: Dev) -> Self {
        self.paths.insert(
            path.to_owned(),
            Identity {
                kind: Kind::Block,
                dev: Dev::new(0, 5),
                rdev,
            },
        );
        self
    }

    /// A path that leads to something that is neither (a directory, a socket).
    pub fn other(mut self, path: &str) -> Self {
        self.paths.insert(
            path.to_owned(),
            Identity {
                kind: Kind::Other,
                dev: Dev::new(0, 5),
                rdev: Dev::new(0, 0),
            },
        );
        self
    }

    pub fn mounts(mut self, table: &str) -> Self {
        self.mountinfo = Some(table.to_owned());
        self
    }

    /// `dev` is made of `under`.
    pub fn made_of(mut self, dev: Dev, under: &[Dev]) -> Self {
        self.slaves.insert(dev, under.to_vec());
        self
    }

    /// What `dev` is made of cannot be read.
    pub fn unreadable(mut self, dev: Dev) -> Self {
        self.unreadable.insert(dev);
        self
    }
}

impl Host for FakeHost {
    fn identify(&self, path: &str) -> Result<Identity, HostError> {
        self.paths.get(path).copied().ok_or(HostError)
    }

    fn mountinfo(&self) -> Result<String, HostError> {
        self.mountinfo.clone().ok_or(HostError)
    }

    fn slaves(&self, dev: Dev) -> Result<Vec<Dev>, HostError> {
        if self.unreadable.contains(&dev) {
            return Err(HostError);
        }
        Ok(self.slaves.get(&dev).cloned().unwrap_or_default())
    }
}

#[cfg(test)]
mod tests;
