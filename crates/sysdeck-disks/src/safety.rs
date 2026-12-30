//! Safety barriers and input checks before any request reaches UDisks2.
//!
//! Nothing mounted on a critical path of the running system is unmounted, and no destructive
//! action (formatting, replacing a partition table, deleting or resizing a partition, or powering
//! off a drive) is allowed while any block in the target's dependency subtree is mounted, active
//! swap, or an unlocked LUKS container.

use crate::model::{Block, Drive, Snapshot};

mod inputs;
pub use inputs::{parse_size_bytes, valid_label};

/// Paths that hold the running system and must never be unmounted or wiped from here.
pub const CRITICAL_MOUNTS: &[&str] = &[
    "/",
    "/boot",
    "/boot/efi",
    "/efi",
    "/nix",
    "/nix/store",
    "/usr",
    "/var",
];

/// Recursion cap when walking nested partition / LUKS / cleartext trees.
const MAX_DEPTH: usize = 8;
/// MBR (`dos`) 32-bit LBA limit assuming 512-byte sectors (~2 TiB).
pub const MBR_MAX_BYTES: u64 = 0xFFFF_FFFF_u64 * 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Denial {
    CriticalMount,
    ReadOnly,
    InUse,
    NotMounted,
    PartitionedDisk,
    NotPartition,
    NotResizable,
    CannotShrinkXfs,
    NotRemovable,
    MbrLimit,
    /// Part of a ZFS pool, a RAID or an LVM group: not a filesystem of its own.
    PoolMember,
}

pub fn has_critical_mount(block: &Block) -> bool {
    block
        .mounts
        .iter()
        .any(|m| CRITICAL_MOUNTS.contains(&m.as_str()))
}

fn children_of<'a>(snapshot: &'a Snapshot, block: &'a Block) -> Vec<&'a Block> {
    let mut kids = snapshot.partitions_of(&block.object_path);
    if let Some(clear_path) = &block.cleartext
        && let Some(clear) = snapshot.block(clear_path)
    {
        kids.push(clear);
    }
    for other in &snapshot.blocks {
        if other.crypto_backing.as_deref() == Some(block.object_path.as_str())
            && !kids.iter().any(|k| k.object_path == other.object_path)
        {
            kids.push(other);
        }
    }
    kids
}

/// True if `block` or any transitive dependent (partition, LUKS cleartext, nested container) holds
/// a critical mount of the running system.
pub fn tree_has_critical_mount(snapshot: &Snapshot, block: &Block) -> bool {
    fn walk(snapshot: &Snapshot, block: &Block, depth: usize) -> bool {
        if has_critical_mount(block) {
            return true;
        }
        if depth >= MAX_DEPTH {
            return true;
        }
        children_of(snapshot, block)
            .into_iter()
            .any(|child| walk(snapshot, child, depth + 1))
    }
    walk(snapshot, block, 0)
}

/// True if `block` or any transitive dependent is mounted, active swap, an open LUKS container,
/// or a member of a pool, a RAID or an LVM group (`_member`): what is assembled from it (the PV
/// of the root, a pool that is imported) has no mount of this block to be seen by, so a member
/// counts as in use until it is taken out of its group in Volumes (finding A-24 of the audit of
/// 2026-12-29).
pub fn tree_in_use(snapshot: &Snapshot, block: &Block) -> bool {
    fn walk(snapshot: &Snapshot, block: &Block, depth: usize) -> bool {
        if !block.mounts.is_empty()
            || block.swap_active
            || block.cleartext.is_some()
            || block.id_type.ends_with("_member")
        {
            return true;
        }
        if depth >= MAX_DEPTH {
            return true;
        }
        children_of(snapshot, block)
            .into_iter()
            .any(|child| walk(snapshot, child, depth + 1))
    }
    walk(snapshot, block, 0)
}

/// Whether a block can be mounted: what ends in `_member` (`zfs_member`, `LVM2_member`,
/// `linux_raid_member`...) belongs to something that is assembled, not mounted, and mounting it
/// can only fail (or, where it does not, show the raw side of a pool).
pub fn check_mount(block: &Block) -> Result<(), Denial> {
    if block.id_type.ends_with("_member") {
        return Err(Denial::PoolMember);
    }
    Ok(())
}

pub fn check_unmount(block: &Block) -> Result<(), Denial> {
    if block.mounts.is_empty() {
        return Err(Denial::NotMounted);
    }
    if has_critical_mount(block) {
        return Err(Denial::CriticalMount);
    }
    Ok(())
}

pub fn check_lock(snapshot: &Snapshot, block: &Block) -> Result<(), Denial> {
    if tree_has_critical_mount(snapshot, block) {
        return Err(Denial::CriticalMount);
    }
    if children_of(snapshot, block)
        .into_iter()
        .any(|child| tree_in_use(snapshot, child))
    {
        return Err(Denial::InUse);
    }
    Ok(())
}

pub fn check_power_off(snapshot: &Snapshot, drive: &Drive) -> Result<(), Denial> {
    if !drive.can_power_off && !drive.removable {
        return Err(Denial::NotRemovable);
    }
    for block in snapshot
        .blocks
        .iter()
        .filter(|b| b.drive.as_deref() == Some(drive.object_path.as_str()))
    {
        if tree_has_critical_mount(snapshot, block) {
            return Err(Denial::CriticalMount);
        }
        if tree_in_use(snapshot, block) {
            return Err(Denial::InUse);
        }
    }
    Ok(())
}

pub fn check_format(snapshot: &Snapshot, block: &Block) -> Result<(), Denial> {
    if block.read_only {
        return Err(Denial::ReadOnly);
    }
    if block.table_type.is_some() {
        return Err(Denial::PartitionedDisk);
    }
    if tree_has_critical_mount(snapshot, block) {
        return Err(Denial::CriticalMount);
    }
    if tree_in_use(snapshot, block) {
        return Err(Denial::InUse);
    }
    Ok(())
}

pub fn check_new_table(snapshot: &Snapshot, disk: &Block) -> Result<(), Denial> {
    if disk.partition.is_some() || disk.crypto_backing.is_some() {
        return Err(Denial::NotPartition);
    }
    if disk.read_only {
        return Err(Denial::ReadOnly);
    }
    if tree_has_critical_mount(snapshot, disk) {
        return Err(Denial::CriticalMount);
    }
    if tree_in_use(snapshot, disk) {
        return Err(Denial::InUse);
    }
    Ok(())
}

pub fn check_create_partition(
    snapshot: &Snapshot,
    disk_path: &str,
    offset: u64,
    size: u64,
) -> Result<(), Denial> {
    let Some(disk) = snapshot.block(disk_path) else {
        return Err(Denial::NotPartition);
    };
    if disk.read_only {
        return Err(Denial::ReadOnly);
    }
    if disk.table_type.as_deref() == Some("dos") {
        if offset >= MBR_MAX_BYTES || offset.saturating_add(size) > MBR_MAX_BYTES {
            return Err(Denial::MbrLimit);
        }
        let parts = snapshot.partitions_of(&disk.object_path);
        let containers: Vec<(u64, u64)> = parts
            .iter()
            .filter_map(|b| b.partition.as_ref())
            .filter(|p| p.is_container)
            .map(|p| (p.offset, p.offset.saturating_add(p.size)))
            .collect();
        let in_extended = containers
            .iter()
            .any(|(start, end)| offset >= *start && offset < *end);
        if !in_extended {
            let primary_slots = parts
                .iter()
                .filter_map(|b| b.partition.as_ref())
                .filter(|p| {
                    p.is_container
                        || !containers
                            .iter()
                            .any(|(s, e)| p.offset >= *s && p.offset < *e)
                })
                .count();
            if primary_slots >= 4 {
                return Err(Denial::MbrLimit);
            }
        }
    }
    Ok(())
}

pub fn check_delete_partition(snapshot: &Snapshot, part: &Block) -> Result<(), Denial> {
    let Some(info) = &part.partition else {
        return Err(Denial::NotPartition);
    };
    if part.read_only
        || snapshot
            .block(&info.table_block)
            .is_some_and(|disk| disk.read_only)
    {
        return Err(Denial::ReadOnly);
    }
    if tree_has_critical_mount(snapshot, part) {
        return Err(Denial::CriticalMount);
    }
    if tree_in_use(snapshot, part) {
        return Err(Denial::InUse);
    }
    Ok(())
}

pub fn check_resize(
    snapshot: &Snapshot,
    part: &Block,
    new_size: Option<u64>,
) -> Result<(), Denial> {
    let Some(info) = &part.partition else {
        return Err(Denial::NotPartition);
    };
    if info.is_container {
        return Err(Denial::NotResizable);
    }
    if part.read_only {
        return Err(Denial::ReadOnly);
    }
    if tree_has_critical_mount(snapshot, part) {
        return Err(Denial::CriticalMount);
    }
    if tree_in_use(snapshot, part) {
        return Err(Denial::InUse);
    }
    if let Some(target) = new_size
        && target < part.size
    {
        if part.id_type == "xfs" {
            return Err(Denial::CannotShrinkXfs);
        }
        if !part.has_filesystem || !matches!(part.id_type.as_str(), "ext4" | "btrfs") {
            return Err(Denial::NotResizable);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
