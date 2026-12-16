//! What may be touched: nothing that the running system stands on, and nothing that is in
//! use. The same barriers as the Disks panel, for the devices of arrays and volumes.

use crate::blocks::{Block, Blocks};

/// Mount points of the running system: a device with one of these in its tree is never
/// touched.
pub const CRITICAL_MOUNTS: [&str; 8] = [
    "/",
    "/boot",
    "/boot/efi",
    "/efi",
    "/nix",
    "/nix/store",
    "/usr",
    "/var",
];

/// How deep the tree of a device is followed.
const DEPTH: usize = 4;

/// Why something may not be done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Denial {
    /// The system stands on it.
    Critical,
    /// Something is mounted, or is swap, or is opened.
    InUse,
    /// It is not there any more.
    Gone,
}

/// The device and everything that hangs from it: its partitions and the opened contents of
/// a locked volume, down to `DEPTH` levels.
pub fn tree<'a>(blocks: &'a Blocks, root: &str) -> Vec<&'a Block> {
    let mut found: Vec<&Block> = blocks.get(root).into_iter().collect();
    let mut from = 0;
    for _ in 0..DEPTH {
        let upto = found.len();
        for at in from..upto {
            let parent = found[at].path.clone();
            let cleartext = found[at].cleartext.clone();
            for block in &blocks.0 {
                let child = block.table_of.as_deref() == Some(parent.as_str())
                    || cleartext.as_deref() == Some(block.path.as_str());
                if child && !found.iter().any(|f| f.path == block.path) {
                    found.push(block);
                }
            }
        }
        from = upto;
    }
    found
}

fn critical(mount: &str) -> bool {
    CRITICAL_MOUNTS.contains(&mount)
}

/// Whether the tree of `root` may be changed.
pub fn check_free(blocks: &Blocks, root: &str) -> Result<(), Denial> {
    let tree = tree(blocks, root);
    if tree.is_empty() {
        return Err(Denial::Gone);
    }
    if tree.iter().flat_map(|b| &b.mounts).any(|m| critical(m)) {
        return Err(Denial::Critical);
    }
    let used = tree
        .iter()
        .any(|b| !b.mounts.is_empty() || b.swap_active || b.cleartext.is_some());
    if used { Err(Denial::InUse) } else { Ok(()) }
}

#[cfg(test)]
mod tests;
