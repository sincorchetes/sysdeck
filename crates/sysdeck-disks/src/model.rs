//! Storage model of the Disks panel: physical drives, SMART health, block devices, partitions,
//! LUKS containers, mounted capacity and unallocated gaps. Everything from UDisks2 or `statvfs`
//! is untrusted: counts are bounded and strings are cleaned of control characters.

pub const MAX_DRIVES: usize = 64;
pub const MAX_BLOCKS: usize = 256;
pub const MAX_MOUNTS: usize = 16;
pub const MAX_TEXT: usize = 120;
pub const MAX_LABEL: usize = 32;
/// 1 MiB alignment reserved at both ends of a partitioned disk and for new partitions.
pub const ALIGN: u64 = 1024 * 1024;
/// Smallest unallocated gap offered for creating a partition (4 MiB).
pub const MIN_GAP: u64 = 4 * ALIGN;

/// Replaces control characters and bounds external text.
pub fn clean(text: &str) -> String {
    text.chars()
        .take(MAX_TEXT)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// Filesystems offered when formatting or creating a partition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FsKind {
    Ext4,
    Btrfs,
    Xfs,
    Vfat,
    Exfat,
    Swap,
}

impl FsKind {
    pub const ALL: [Self; 6] = [
        Self::Ext4,
        Self::Btrfs,
        Self::Xfs,
        Self::Vfat,
        Self::Exfat,
        Self::Swap,
    ];

    pub fn udisks_name(self) -> &'static str {
        match self {
            Self::Ext4 => "ext4",
            Self::Btrfs => "btrfs",
            Self::Xfs => "xfs",
            Self::Vfat => "vfat",
            Self::Exfat => "exfat",
            Self::Swap => "swap",
        }
    }

    pub fn takes_ownership(self) -> bool {
        matches!(self, Self::Ext4 | Self::Btrfs | Self::Xfs)
    }

    pub fn max_label(self) -> usize {
        match self {
            Self::Vfat => 11,
            Self::Xfs => 12,
            Self::Exfat => 15,
            Self::Ext4 | Self::Swap => 16,
            Self::Btrfs => MAX_LABEL,
        }
    }
}

/// Partition table kinds offered on a whole disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableKind {
    Gpt,
    Mbr,
}

impl TableKind {
    pub const ALL: [Self; 2] = [Self::Gpt, Self::Mbr];

    pub fn udisks_name(self) -> &'static str {
        match self {
            Self::Gpt => "gpt",
            Self::Mbr => "dos",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Gpt => "GPT",
            Self::Mbr => "MBR (DOS)",
        }
    }
}

/// SMART health reported by ATA or NVMe interfaces on a drive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Smart {
    pub failing: bool,
    pub temperature_c: Option<i32>,
    pub power_on_hours: Option<u64>,
    pub bad_sectors: Option<i64>,
    pub wear_percent: Option<u8>,
    pub updated: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drive {
    pub object_path: String,
    pub model: String,
    pub serial: String,
    pub revision: String,
    pub size: u64,
    pub bus: String,
    pub removable: bool,
    pub can_power_off: bool,
    pub rotation_rate: i32,
    pub smart_supported: bool,
    pub smart: Option<Smart>,
}

/// Free and total bytes on a mounted filesystem, from `statvfs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Space {
    pub total: u64,
    pub available: u64,
}

impl Space {
    pub fn used(self) -> u64 {
        self.total.saturating_sub(self.available)
    }

    pub fn percent_used(self) -> u8 {
        if self.total == 0 {
            return 0;
        }
        u8::try_from((self.used().saturating_mul(100)) / self.total).unwrap_or(100)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartitionInfo {
    pub number: u32,
    pub offset: u64,
    pub size: u64,
    pub name: String,
    pub part_uuid: String,
    pub table_block: String,
    pub is_container: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub object_path: String,
    /// Full device node, e.g. `/dev/nvme0n1p2`.
    pub device: String,
    pub drive: Option<String>,
    pub size: u64,
    pub read_only: bool,
    pub hint_system: bool,
    pub id_usage: String,
    pub id_type: String,
    pub label: String,
    pub uuid: String,
    /// `Some("gpt")` or `Some("dos")` when this block carries a partition table.
    pub table_type: Option<String>,
    pub partition: Option<PartitionInfo>,
    pub has_filesystem: bool,
    pub mounts: Vec<String>,
    pub space: Option<Space>,
    pub has_swap: bool,
    pub swap_active: bool,
    pub is_encrypted: bool,
    /// Object path of the unlocked cleartext block, when unlocked.
    pub cleartext: Option<String>,
    /// Object path of the encrypted backing block, when this is a cleartext mapper device.
    pub crypto_backing: Option<String>,
}

impl Block {
    /// Short kernel name used for destructive confirmation, e.g. `sdb1` or `nvme0n1`.
    pub fn short_name(&self) -> &str {
        self.device
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.device)
    }
}

/// An unallocated contiguous span on a partitioned disk where a partition may be created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gap {
    pub disk_path: String,
    pub disk_device: String,
    pub offset: u64,
    pub size: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub drives: Vec<Drive>,
    pub blocks: Vec<Block>,
}

impl Snapshot {
    pub fn block(&self, path: &str) -> Option<&Block> {
        self.blocks.iter().find(|b| b.object_path == path)
    }

    pub fn drive(&self, path: &str) -> Option<&Drive> {
        self.drives.iter().find(|d| d.object_path == path)
    }

    /// Direct partitions belonging to `disk_path`, ordered by offset.
    pub fn partitions_of(&self, disk_path: &str) -> Vec<&Block> {
        let mut parts: Vec<&Block> = self
            .blocks
            .iter()
            .filter(|b| {
                b.partition
                    .as_ref()
                    .is_some_and(|p| p.table_block == disk_path)
            })
            .collect();
        parts.sort_by_key(|b| {
            b.partition
                .as_ref()
                .map_or((0, 0), |p| (p.offset, p.number))
        });
        parts
    }

    /// Unallocated aligned gaps of at least [`MIN_GAP`] on a partitioned disk.
    pub fn gaps_of(&self, disk: &Block) -> Vec<Gap> {
        if disk.table_type.is_none() || disk.size <= 2 * ALIGN {
            return Vec::new();
        }
        let usable_end = (disk.size - ALIGN) & !(ALIGN - 1);
        let mut cursor = ALIGN;
        let mut gaps = Vec::new();
        for part in self.partitions_of(&disk.object_path) {
            let Some(info) = &part.partition else {
                continue;
            };
            if info.is_container {
                continue;
            }
            let start = info.offset;
            if start > cursor {
                let end = start.min(usable_end) & !(ALIGN - 1);
                if end.saturating_sub(cursor) >= MIN_GAP {
                    gaps.push(Gap {
                        disk_path: disk.object_path.clone(),
                        disk_device: disk.device.clone(),
                        offset: cursor,
                        size: end - cursor,
                    });
                }
            }
            let after = info.offset.saturating_add(info.size);
            let aligned_after = after.saturating_add(ALIGN - 1) & !(ALIGN - 1);
            cursor = cursor.max(aligned_after);
        }
        if usable_end > cursor && usable_end - cursor >= MIN_GAP {
            gaps.push(Gap {
                disk_path: disk.object_path.clone(),
                disk_device: disk.device.clone(),
                offset: cursor,
                size: usable_end - cursor,
            });
        }
        gaps
    }

    /// Maximum size `part` could grow into (its own size plus any immediately following free space).
    pub fn max_resize_of(&self, part: &Block) -> u64 {
        let Some(info) = &part.partition else {
            return part.size;
        };
        let Some(disk) = self.block(&info.table_block) else {
            return part.size;
        };
        let usable_end = disk.size.saturating_sub(ALIGN) & !(ALIGN - 1);
        let next_start = self
            .partitions_of(&disk.object_path)
            .into_iter()
            .filter(|other| other.object_path != part.object_path)
            .filter_map(|other| other.partition.as_ref())
            .filter(|other| !other.is_container && other.offset > info.offset)
            .map(|other| other.offset)
            .min()
            .unwrap_or(usable_end)
            .min(usable_end);
        next_start.saturating_sub(info.offset).max(part.size)
    }
}

#[cfg(test)]
mod tests;
