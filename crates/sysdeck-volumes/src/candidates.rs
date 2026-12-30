//! The devices that may be given to something new (an array, a volume group): free ones, and
//! the check made again right before they are used.

use crate::{
    blocks::{Block, Blocks},
    format::size,
    safety::{self, Denial},
    udisks::Trouble,
};

/// Smallest device taken, in bytes.
pub const SMALLEST: u64 = 64 << 20;

/// A device as the user saw it when choosing it: what it was and how big, so that a device
/// that is something else by the time it is used is not touched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pinned {
    pub block: String,
    pub device: String,
    pub size: u64,
}

fn other(text: &str) -> Trouble {
    Trouble::Other(text.to_owned())
}

pub fn denial(denial: Denial) -> Trouble {
    other(match denial {
        Denial::Critical => "the system stands on it; refused",
        Denial::InUse => "it is mounted, in use as swap or opened; refused",
        Denial::Gone => "it is not there any more; aborted",
    })
}

/// Whether the device may be given to an array or a volume group: nothing is on it that is
/// in use, and it is not already part of an array, a volume group or another volume.
pub fn check_candidate(blocks: &Blocks, block: &Block) -> Result<(), Trouble> {
    if block.read_only {
        return Err(other("it is read-only; refused"));
    }
    if block.size < SMALLEST {
        return Err(other("it is too small; refused"));
    }
    if block.has_table || block.is_container {
        return Err(other(
            "it has a partition table: use its partitions; refused",
        ));
    }
    // A member of anything (`zfs_member` too, which blkid counts as a filesystem): a pool that is
    // imported has no mount of this block to be seen by (finding A-24 of the audit of 2026-12-29).
    if block.md_raid.is_some()
        || block.md_member.is_some()
        || block.id_usage == "raid"
        || block.id_type.ends_with("_member")
    {
        return Err(other(
            "it already belongs to an array or a volume group; refused",
        ));
    }
    // The opened contents of a LUKS volume (a `/dev/dm-*`) are a disk like another; any other
    // device-mapper name is the face of a volume group or of something unknown.
    // UDisks2 names them `/dev/dm-N` or, as it found on a real system, `/dev/mapper/name`.
    let luks = block.crypto_backing.is_some() && block.lvm_volume.is_none();
    let mapped = block.device.starts_with("/dev/dm-") || block.device.starts_with("/dev/mapper/");
    if block.lvm_volume.is_some() || block.device.starts_with("/dev/md") || (mapped && !luks) {
        return Err(other("it is the face of another volume; refused"));
    }
    safety::check_free(blocks, &block.path).map_err(denial)
}

pub fn is_candidate(blocks: &Blocks, block: &Block) -> bool {
    check_candidate(blocks, block).is_ok()
}

/// The device as it is now, if it is still the one that was chosen.
pub fn pinned<'a>(blocks: &'a Blocks, pin: &Pinned) -> Result<&'a Block, Trouble> {
    let live = blocks
        .get(&pin.block)
        .ok_or_else(|| other("a device is not there any more; aborted"))?;
    if live.device != pin.device || live.size != pin.size {
        return Err(other("a device is not the one that was chosen; aborted"));
    }
    Ok(live)
}

/// A device on offer, as the user reads it.
pub fn describe(device: &str, bytes: u64, what: &str) -> String {
    if what.is_empty() {
        format!("{device} ({})", size(bytes))
    } else {
        format!("{device} ({}, {what}: erased)", size(bytes))
    }
}

/// The devices that may be chosen, each with what it says in the list.
pub fn offered(blocks: &Blocks) -> Vec<(Pinned, String)> {
    blocks
        .0
        .iter()
        .filter(|block| is_candidate(blocks, block))
        .map(|block| {
            let what = if block.id_usage.is_empty() {
                ""
            } else {
                block.id_type.as_str()
            };
            let pin = Pinned {
                block: block.path.clone(),
                device: block.device.clone(),
                size: block.size,
            };
            let mut label = describe(&block.device, block.size, what);
            if block.crypto_backing.is_some() {
                label.push_str(" · unlocked LUKS");
            }
            (pin, label)
        })
        .collect()
}

#[cfg(test)]
mod tests;
