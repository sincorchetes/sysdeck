//! Safety barriers and input checks before any request reaches UDisks2.
//!
//! Nothing mounted on a critical path of the running system is unmounted, and no destructive
//! action (formatting, replacing a partition table, deleting or resizing a partition, or powering
//! off a drive) is allowed while the target or any of its children is mounted, active swap, or an
//! unlocked LUKS container.

use crate::model::{ALIGN, Block, Drive, FsKind, MIN_GAP, Snapshot};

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
}

pub fn has_critical_mount(block: &Block) -> bool {
    block
        .mounts
        .iter()
        .any(|m| CRITICAL_MOUNTS.contains(&m.as_str()))
}

/// Whether `block` itself (or its unlocked LUKS cleartext) is currently mounted, active swap, or
/// open.
pub fn block_in_use(snapshot: &Snapshot, block: &Block) -> bool {
    !block.mounts.is_empty() || block.swap_active || block.cleartext.is_some() || {
        // Guard even if `snapshot` omitted the cleartext path on the parent.
        snapshot
            .blocks
            .iter()
            .any(|b| b.crypto_backing.as_deref() == Some(block.object_path.as_str()))
    }
}

/// Whether a whole disk or any partition on it is in use.
pub fn disk_in_use(snapshot: &Snapshot, disk: &Block) -> bool {
    block_in_use(snapshot, disk)
        || snapshot
            .partitions_of(&disk.object_path)
            .into_iter()
            .any(|part| block_in_use(snapshot, part))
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
    if let Some(clear_path) = &block.cleartext
        && let Some(clear) = snapshot.block(clear_path)
    {
        if has_critical_mount(clear) {
            return Err(Denial::CriticalMount);
        }
        if !clear.mounts.is_empty() || clear.swap_active {
            return Err(Denial::InUse);
        }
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
        if has_critical_mount(block)
            || snapshot
                .partitions_of(&block.object_path)
                .into_iter()
                .any(has_critical_mount)
        {
            return Err(Denial::CriticalMount);
        }
        if disk_in_use(snapshot, block) {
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
    if has_critical_mount(block) {
        return Err(Denial::CriticalMount);
    }
    if block_in_use(snapshot, block) {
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
    if snapshot
        .partitions_of(&disk.object_path)
        .into_iter()
        .any(has_critical_mount)
        || has_critical_mount(disk)
    {
        return Err(Denial::CriticalMount);
    }
    if disk_in_use(snapshot, disk) {
        return Err(Denial::InUse);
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
    if has_critical_mount(part) {
        return Err(Denial::CriticalMount);
    }
    if block_in_use(snapshot, part) {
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
    if has_critical_mount(part) {
        return Err(Denial::CriticalMount);
    }
    if block_in_use(snapshot, part) {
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

/// Checks a filesystem label against the limits and character set of `fs`.
pub fn valid_label(fs: FsKind, label: &str) -> bool {
    if label.is_empty() {
        return true;
    }
    if label.chars().count() > fs.max_label() || label.len() > fs.max_label() * 4 {
        return false;
    }
    if label.chars().any(|c| {
        c.is_control() || matches!(c, '/' | '\\' | ':' | '"' | '*' | '?' | '<' | '>' | '|')
    }) {
        return false;
    }
    if fs == FsKind::Vfat {
        return label.is_ascii() && label.len() <= 11;
    }
    true
}

/// Parses a human size like `512M`, `20G`, or empty/`max` into 1-MiB-aligned bytes in
/// `MIN_GAP..=max_bytes`.
pub fn parse_size_bytes(input: &str, max_bytes: u64) -> Option<u64> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("max") {
        return (max_bytes >= MIN_GAP).then_some(max_bytes);
    }
    let lower = trimmed.to_ascii_lowercase();
    let (digits, mult) = if let Some(n) = lower
        .strip_suffix("gib")
        .or_else(|| lower.strip_suffix('g'))
    {
        (n.trim(), 1024 * 1024 * 1024_u64)
    } else {
        let n = lower
            .strip_suffix("mib")
            .or_else(|| lower.strip_suffix('m'))?;
        (n.trim(), 1024 * 1024_u64)
    };
    let count: u64 = digits.parse().ok()?;
    let raw = count.checked_mul(mult)?;
    if raw > max_bytes {
        return None;
    }
    let aligned = if raw == max_bytes {
        max_bytes
    } else {
        raw & !(ALIGN - 1)
    };
    (aligned >= MIN_GAP && aligned <= max_bytes).then_some(aligned)
}

#[cfg(test)]
mod tests;
