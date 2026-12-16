//! The block devices of the system as far as this panel needs them: what they are, whether
//! anything uses them, and how they hang from one another (a partition from its disk, the
//! cleartext of a locked volume from its backing device, an array from its members).

use crate::props::{
    Interfaces, Objects, bool_prop, cstr_list_prop, cstr_prop, obj_prop, str_prop, u64_prop,
    valid_block_path,
};

const IF_BLOCK: &str = "org.freedesktop.UDisks2.Block";
const IF_TABLE: &str = "org.freedesktop.UDisks2.PartitionTable";
const IF_PART: &str = "org.freedesktop.UDisks2.Partition";
const IF_FS: &str = "org.freedesktop.UDisks2.Filesystem";
const IF_SWAP: &str = "org.freedesktop.UDisks2.Swapspace";
const IF_ENC: &str = "org.freedesktop.UDisks2.Encrypted";
const IF_PV: &str = "org.freedesktop.UDisks2.PhysicalVolume";
const IF_LV_BLOCK: &str = "org.freedesktop.UDisks2.Block.LVM2";
const IF_BTRFS: &str = "org.freedesktop.UDisks2.Filesystem.BTRFS";

/// Most block devices kept.
pub const MAX_BLOCKS: usize = 512;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Block {
    pub path: String,
    /// `/dev/sdb1`.
    pub device: String,
    pub size: u64,
    pub read_only: bool,
    /// `filesystem`, `raid`, `crypto`, `other`, or nothing.
    pub id_usage: String,
    /// `ext4`, `linux_raid_member`, `LVM2_member`...
    pub id_type: String,
    pub label: String,
    /// The identifier of what is on it (a filesystem shared by several devices has one).
    pub uuid: String,
    /// Has the interface of Btrfs: it is a Btrfs filesystem UDisks2 can manage.
    pub btrfs: bool,
    /// Has a partition table: it is a disk with partitions.
    pub has_table: bool,
    /// The disk this is a partition of.
    pub table_of: Option<String>,
    pub is_container: bool,
    pub mounts: Vec<String>,
    pub swap_active: bool,
    /// The block device with the opened contents of this locked volume.
    pub cleartext: Option<String>,
    /// The locked volume this is the opened contents of.
    pub crypto_backing: Option<String>,
    /// The array this device is the face of.
    pub md_raid: Option<String>,
    /// The array this device belongs to, assembled or not.
    pub md_member: Option<String>,
    /// The volume group this device is a physical volume of.
    pub lvm_group: Option<String>,
    /// How much of it no logical volume uses, when it is a physical volume.
    pub pv_free: u64,
    /// The logical volume this device is the face of.
    pub lvm_volume: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Blocks(pub Vec<Block>);

fn parse(path: &str, ifs: &Interfaces) -> Option<Block> {
    let p = ifs.get(IF_BLOCK)?;
    if bool_prop(p, "HintIgnore") {
        return None;
    }
    let preferred = cstr_prop(p, "PreferredDevice");
    let device = if preferred.is_empty() {
        cstr_prop(p, "Device")
    } else {
        preferred
    };
    if device.is_empty() {
        return None;
    }
    let size = u64_prop(p, "Size").unwrap_or(0);
    if size == 0 && device.starts_with("/dev/loop") {
        return None;
    }
    let part = ifs.get(IF_PART);
    Some(Block {
        path: path.to_owned(),
        device,
        size,
        read_only: bool_prop(p, "ReadOnly"),
        id_usage: str_prop(p, "IdUsage"),
        id_type: str_prop(p, "IdType"),
        label: str_prop(p, "IdLabel"),
        uuid: str_prop(p, "IdUUID"),
        btrfs: ifs.contains_key(IF_BTRFS),
        has_table: ifs.contains_key(IF_TABLE),
        table_of: part
            .and_then(|part| obj_prop(part, "Table"))
            .filter(|t| valid_block_path(t)),
        is_container: part.is_some_and(|part| bool_prop(part, "IsContainer")),
        mounts: ifs
            .get(IF_FS)
            .map(|fs| cstr_list_prop(fs, "MountPoints"))
            .unwrap_or_default(),
        swap_active: ifs.get(IF_SWAP).is_some_and(|s| bool_prop(s, "Active")),
        cleartext: ifs
            .get(IF_ENC)
            .and_then(|e| obj_prop(e, "CleartextDevice"))
            .filter(|c| valid_block_path(c)),
        crypto_backing: obj_prop(p, "CryptoBackingDevice").filter(|b| valid_block_path(b)),
        md_raid: obj_prop(p, "MDRaid"),
        md_member: obj_prop(p, "MDRaidMember"),
        lvm_group: ifs.get(IF_PV).and_then(|pv| obj_prop(pv, "VolumeGroup")),
        lvm_volume: ifs
            .get(IF_LV_BLOCK)
            .and_then(|b| obj_prop(b, "LogicalVolume")),
        pv_free: ifs
            .get(IF_PV)
            .and_then(|pv| u64_prop(pv, "FreeSize"))
            .unwrap_or(0),
    })
}

impl Blocks {
    pub fn of(objects: &Objects) -> Self {
        let mut blocks: Vec<Block> = objects
            .iter()
            .filter(|(path, _)| valid_block_path(path.as_str()))
            .filter_map(|(path, ifs)| parse(path.as_str(), ifs))
            .collect();
        blocks.sort_by(|a, b| a.device.cmp(&b.device).then(a.path.cmp(&b.path)));
        blocks.truncate(MAX_BLOCKS);
        Self(blocks)
    }

    pub fn get(&self, path: &str) -> Option<&Block> {
        self.0.iter().find(|block| block.path == path)
    }

    /// The block device that is the face of the array `array`.
    pub fn face_of(&self, array: &str) -> Option<&Block> {
        self.0
            .iter()
            .find(|block| block.md_raid.as_deref() == Some(array))
    }
}

#[cfg(test)]
mod tests;
