//! Whether a block device is made of another one, by walking what it is made of: a partition, a
//! `dm-crypt` or a mirror over a logical volume is the volume. The walk is **bounded**, and what does
//! not end inside the bounds is not "no": it is "not known".

use std::collections::HashSet;

use crate::host::{Dev, Host};

/// How many levels of devices on devices are followed.
pub const MAX_DEPTH: usize = 8;
/// How many devices are looked at in all.
pub const MAX_NODES: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// `wanted` is `start` or is somewhere under it.
    Yes,
    /// The whole of what `start` is made of was looked at and `wanted` is not in it.
    No,
    /// The bounds were reached, the devices form a loop, or the machine could not say: **nothing is
    /// known**, and it is not taken for `No`.
    Unknown,
}

pub fn reaches<H: Host>(host: &H, start: Dev, wanted: Dev) -> Reach {
    let mut walk = Walk {
        host,
        wanted,
        seen: HashSet::new(),
        path: Vec::new(),
        unknown: false,
    };
    if walk.visit(start) {
        Reach::Yes
    } else if walk.unknown {
        Reach::Unknown
    } else {
        Reach::No
    }
}

struct Walk<'a, H> {
    host: &'a H,
    wanted: Dev,
    /// Every device looked at (a device under two others is looked at once).
    seen: HashSet<Dev>,
    /// The devices from the start to the one being looked at: meeting one of them again is a loop.
    path: Vec<Dev>,
    unknown: bool,
}

impl<H: Host> Walk<'_, H> {
    /// `true` when `wanted` was found.
    fn visit(&mut self, dev: Dev) -> bool {
        if dev == self.wanted {
            return true;
        }
        if self.path.contains(&dev) {
            self.unknown = true;
            return false;
        }
        if !self.seen.insert(dev) {
            return false;
        }
        if self.seen.len() > MAX_NODES || self.path.len() >= MAX_DEPTH {
            self.unknown = true;
            return false;
        }
        let Ok(under) = self.host.slaves(dev) else {
            self.unknown = true;
            return false;
        };
        self.path.push(dev);
        let found = under.into_iter().any(|next| self.visit(next));
        self.path.pop();
        found
    }
}

#[cfg(test)]
mod tests;
