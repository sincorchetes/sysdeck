//! Converts `org.freedesktop.UDisks2` `GetManagedObjects` replies into [`Snapshot`].
//!
//! Only objects under `/org/freedesktop/UDisks2/drives/` and `/org/freedesktop/UDisks2/block_devices/`
//! are accepted, counts are bounded, NUL-terminated byte strings are decoded safely, and properties
//! of unexpected types are skipped without panicking.

use std::collections::HashMap;

use zbus::{OwnedObjectPath, OwnedVariant};

use crate::model::{
    Block, Drive, MAX_BLOCKS, MAX_DRIVES, MAX_MOUNTS, PartitionInfo, Smart, Snapshot, clean,
};

pub type Properties = HashMap<String, OwnedVariant>;
pub type Interfaces = HashMap<String, Properties>;
pub type Objects = HashMap<OwnedObjectPath, Interfaces>;

pub const DRIVE_PREFIX: &str = "/org/freedesktop/UDisks2/drives/";
pub const BLOCK_PREFIX: &str = "/org/freedesktop/UDisks2/block_devices/";

const IF_DRIVE: &str = "org.freedesktop.UDisks2.Drive";
const IF_ATA: &str = "org.freedesktop.UDisks2.Drive.Ata";
const IF_NVME: &str = "org.freedesktop.UDisks2.NVMe.Controller";
const IF_BLOCK: &str = "org.freedesktop.UDisks2.Block";
const IF_TABLE: &str = "org.freedesktop.UDisks2.PartitionTable";
const IF_PART: &str = "org.freedesktop.UDisks2.Partition";
const IF_FS: &str = "org.freedesktop.UDisks2.Filesystem";
const IF_SWAP: &str = "org.freedesktop.UDisks2.Swapspace";
const IF_ENC: &str = "org.freedesktop.UDisks2.Encrypted";

pub fn valid_drive_path(path: &str) -> bool {
    path.starts_with(DRIVE_PREFIX) && path.len() > DRIVE_PREFIX.len()
}

pub fn valid_block_path(path: &str) -> bool {
    path.starts_with(BLOCK_PREFIX) && path.len() > BLOCK_PREFIX.len()
}

pub fn snapshot(objects: &Objects) -> Snapshot {
    let mut drives: Vec<Drive> = objects
        .iter()
        .filter(|(p, _)| valid_drive_path(p.as_str()))
        .filter_map(|(p, ifs)| parse_drive(p.as_str(), ifs))
        .collect();
    drives.sort_by(|a, b| a.object_path.cmp(&b.object_path));
    drives.truncate(MAX_DRIVES);

    let mut blocks: Vec<Block> = objects
        .iter()
        .filter(|(p, _)| valid_block_path(p.as_str()))
        .filter_map(|(p, ifs)| parse_block(p.as_str(), ifs))
        .collect();
    blocks.sort_by(|a, b| {
        a.device
            .cmp(&b.device)
            .then(a.object_path.cmp(&b.object_path))
    });
    blocks.truncate(MAX_BLOCKS);

    Snapshot { drives, blocks }
}

fn parse_drive(path: &str, ifs: &Interfaces) -> Option<Drive> {
    let p = ifs.get(IF_DRIVE)?;
    let vendor = str_prop(p, "Vendor");
    let model_raw = str_prop(p, "Model");
    let full = match (vendor.trim(), model_raw.trim()) {
        ("", m) => m.to_owned(),
        (v, "") => v.to_owned(),
        (v, m) => format!("{v} {m}"),
    };
    let (smart_supported, smart) = parse_smart(ifs);
    Some(Drive {
        object_path: path.to_owned(),
        model: clean(&full),
        serial: clean(&str_prop(p, "Serial")),
        revision: clean(&str_prop(p, "Revision")),
        size: u64_prop(p, "Size").unwrap_or(0),
        bus: clean(&str_prop(p, "ConnectionBus")),
        removable: bool_prop(p, "Removable") || bool_prop(p, "Ejectable"),
        can_power_off: bool_prop(p, "CanPowerOff"),
        rotation_rate: i32_prop(p, "RotationRate").unwrap_or(-1),
        smart_supported,
        smart,
    })
}

fn parse_smart(ifs: &Interfaces) -> (bool, Option<Smart>) {
    if let Some(ata) = ifs.get(IF_ATA) {
        let supported = bool_prop(ata, "SmartSupported");
        let enabled = bool_prop(ata, "SmartEnabled");
        if !supported || !enabled {
            return (supported, None);
        }
        let temp_k = f64_prop(ata, "SmartTemperature").unwrap_or(0.0);
        let temperature_c =
            (temp_k > 100.0 && temp_k < 500.0).then(|| (temp_k - 273.15).round() as i32);
        let secs = u64_prop(ata, "SmartPowerOnSeconds").unwrap_or(0);
        let bad = i64_prop(ata, "SmartNumBadSectors").filter(|n| *n >= 0);
        let updated = u64_prop(ata, "SmartUpdated").filter(|t| *t > 0);
        return (
            true,
            Some(Smart {
                failing: bool_prop(ata, "SmartFailing"),
                temperature_c,
                power_on_hours: (secs > 0).then_some(secs / 3600),
                bad_sectors: bad,
                wear_percent: None,
                updated,
            }),
        );
    }
    if let Some(nvme) = ifs.get(IF_NVME) {
        let updated = u64_prop(nvme, "SmartUpdated").filter(|t| *t > 0);
        let temp_k = u16_prop(nvme, "SmartTemperature").unwrap_or(0);
        let temperature_c = (temp_k > 100 && temp_k < 500).then(|| i32::from(temp_k) - 273);
        let warnings = str_list_prop(nvme, "SmartCriticalWarning");
        let hours = u64_prop(nvme, "SmartPowerOnHours");
        let wear = u8_prop(nvme, "SmartPercentageUsed");
        return (
            true,
            Some(Smart {
                failing: !warnings.is_empty(),
                temperature_c,
                power_on_hours: hours,
                bad_sectors: None,
                wear_percent: wear,
                updated,
            }),
        );
    }
    (false, None)
}

fn parse_block(path: &str, ifs: &Interfaces) -> Option<Block> {
    let p = ifs.get(IF_BLOCK)?;
    if bool_prop(p, "HintIgnore") {
        return None;
    }
    let preferred = cstr_prop(p, "PreferredDevice");
    let raw_dev = cstr_prop(p, "Device");
    let device = if !preferred.is_empty() {
        preferred
    } else {
        raw_dev
    };
    if device.is_empty() {
        return None;
    }
    let size = u64_prop(p, "Size").unwrap_or(0);
    // Empty loop devices (`size == 0`) clutter the list and cannot be formatted or mounted.
    if size == 0 && device.starts_with("/dev/loop") {
        return None;
    }
    let drive = obj_prop(p, "Drive").filter(|d| valid_drive_path(d));
    let crypto_backing = obj_prop(p, "CryptoBackingDevice").filter(|b| valid_block_path(b));
    let table_type = ifs
        .get(IF_TABLE)
        .map(|t| clean(&str_prop(t, "Type")))
        .filter(|t| !t.is_empty());
    let partition = ifs.get(IF_PART).and_then(parse_partition);
    let (has_filesystem, mounts) = match ifs.get(IF_FS) {
        Some(fs) => (true, cstr_list_prop(fs, "MountPoints")),
        None => (false, Vec::new()),
    };
    let (has_swap, swap_active) = match ifs.get(IF_SWAP) {
        Some(sw) => (true, bool_prop(sw, "Active")),
        None => (false, false),
    };
    let (is_encrypted, cleartext) = match ifs.get(IF_ENC) {
        Some(enc) => (
            true,
            obj_prop(enc, "CleartextDevice").filter(|c| valid_block_path(c)),
        ),
        None => (false, None),
    };
    Some(Block {
        object_path: path.to_owned(),
        device: clean(&device),
        drive,
        size,
        read_only: bool_prop(p, "ReadOnly"),
        hint_system: bool_prop(p, "HintSystem"),
        id_usage: clean(&str_prop(p, "IdUsage")),
        id_type: clean(&str_prop(p, "IdType")),
        label: clean(&str_prop(p, "IdLabel")),
        uuid: clean(&str_prop(p, "IdUUID")),
        table_type,
        partition,
        has_filesystem,
        mounts,
        space: None,
        has_swap,
        swap_active,
        is_encrypted,
        cleartext,
        crypto_backing,
    })
}

fn parse_partition(p: &Properties) -> Option<PartitionInfo> {
    let table_block = obj_prop(p, "Table").filter(|b| valid_block_path(b))?;
    Some(PartitionInfo {
        number: u32_prop(p, "Number").unwrap_or(0),
        offset: u64_prop(p, "Offset").unwrap_or(0),
        size: u64_prop(p, "Size").unwrap_or(0),
        name: clean(&str_prop(p, "Name")),
        part_uuid: clean(&str_prop(p, "UUID")),
        table_block,
        is_container: bool_prop(p, "IsContainer"),
    })
}

fn str_prop(p: &Properties, k: &str) -> String {
    p.get(k)
        .and_then(|v| v.downcast_ref::<&str>().ok())
        .unwrap_or_default()
        .to_owned()
}

fn bool_prop(p: &Properties, k: &str) -> bool {
    p.get(k)
        .and_then(|v| v.downcast_ref::<bool>().ok())
        .unwrap_or(false)
}

fn u8_prop(p: &Properties, k: &str) -> Option<u8> {
    p.get(k).and_then(|v| v.downcast_ref::<u8>().ok())
}

fn u16_prop(p: &Properties, k: &str) -> Option<u16> {
    p.get(k).and_then(|v| v.downcast_ref::<u16>().ok())
}

fn u32_prop(p: &Properties, k: &str) -> Option<u32> {
    p.get(k).and_then(|v| v.downcast_ref::<u32>().ok())
}

fn i32_prop(p: &Properties, k: &str) -> Option<i32> {
    p.get(k).and_then(|v| v.downcast_ref::<i32>().ok())
}

fn i64_prop(p: &Properties, k: &str) -> Option<i64> {
    p.get(k).and_then(|v| v.downcast_ref::<i64>().ok())
}

fn u64_prop(p: &Properties, k: &str) -> Option<u64> {
    p.get(k).and_then(|v| v.downcast_ref::<u64>().ok())
}

fn f64_prop(p: &Properties, k: &str) -> Option<f64> {
    p.get(k).and_then(|v| v.downcast_ref::<f64>().ok())
}

fn obj_prop(p: &Properties, k: &str) -> Option<String> {
    let path = OwnedObjectPath::try_from(p.get(k)?.clone()).ok()?;
    let s = path.as_str();
    (s != "/" && !s.is_empty()).then(|| s.to_owned())
}

fn cstr_bytes(bytes: &[u8]) -> String {
    let slice = bytes.split(|b| *b == 0).next().unwrap_or(bytes);
    clean(&String::from_utf8_lossy(slice))
}

fn cstr_prop(p: &Properties, k: &str) -> String {
    Vec::<u8>::try_from(match p.get(k) {
        Some(v) => v.clone(),
        None => return String::new(),
    })
    .map(|b| cstr_bytes(&b))
    .unwrap_or_default()
}

fn cstr_list_prop(p: &Properties, k: &str) -> Vec<String> {
    let Some(v) = p.get(k) else {
        return Vec::new();
    };
    Vec::<Vec<u8>>::try_from(v.clone())
        .unwrap_or_default()
        .into_iter()
        .take(MAX_MOUNTS)
        .map(|b| cstr_bytes(&b))
        .filter(|s| !s.is_empty())
        .collect()
}

fn str_list_prop(p: &Properties, k: &str) -> Vec<String> {
    let Some(v) = p.get(k) else {
        return Vec::new();
    };
    Vec::<String>::try_from(v.clone())
        .unwrap_or_default()
        .into_iter()
        .take(MAX_MOUNTS)
        .map(|s| clean(&s))
        .collect()
}
