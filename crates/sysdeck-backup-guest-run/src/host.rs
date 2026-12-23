//! What the placement needs to know of the machine, behind a trait so that it can be tried with a
//! machine of its own: the identity of what a path leads to, the table of mounts, and what a device
//! is made of.

use std::fmt;

/// A device number, as `major:minor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Dev {
    pub major: u32,
    pub minor: u32,
}

impl Dev {
    pub fn new(major: u32, minor: u32) -> Self {
        Self { major, minor }
    }

    /// `8:1`, the way the kernel writes it in `mountinfo` and in `/sys`.
    pub fn parse(text: &str) -> Option<Self> {
        let (major, minor) = text.split_once(':')?;
        let plain = |part: &str| {
            !part.is_empty() && part.len() <= 10 && part.bytes().all(|byte| byte.is_ascii_digit())
        };
        if !(plain(major) && plain(minor)) {
            return None;
        }
        Some(Self::new(major.parse().ok()?, minor.parse().ok()?))
    }
}

impl fmt::Display for Dev {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.major, self.minor)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Regular,
    /// A block device: `rdev` says which.
    Block,
    /// A directory, a socket, a character device: nothing a disk can be.
    Other,
}

/// What a path leads to **once its links are followed**, read on an open descriptor and not on a
/// name that may change: the device that holds it and, for a block device, the device it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Identity {
    pub kind: Kind,
    /// `st_dev`: the file system that holds it.
    pub dev: Dev,
    /// `st_rdev`: for a block device, itself.
    pub rdev: Dev,
}

/// The machine could not say. Never a reason to take a disk for outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostError;

pub trait Host {
    /// Follows the links of `path`, as the kernel does for whoever opens it, and says what it is.
    fn identify(&self, path: &str) -> Result<Identity, HostError>;
    /// `/proc/self/mountinfo`.
    fn mountinfo(&self) -> Result<String, HostError>;
    /// The devices that `dev` is made of (`/sys/dev/block/<dev>/slaves`): empty for a disk or a
    /// partition, an error if the device is not there.
    fn slaves(&self, dev: Dev) -> Result<Vec<Dev>, HostError>;
}

#[cfg(test)]
mod tests;
