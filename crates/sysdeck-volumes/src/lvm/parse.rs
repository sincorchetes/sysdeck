//! Converts the objects of UDisks2 into the groups of a [`Snapshot`].

use super::model::{Lv, MAX_GROUPS, MAX_ITEMS, Pv, Snapshot, Vg};
use crate::{
    blocks::Blocks,
    props::{
        Interfaces, Objects, Properties, bool_prop, obj_prop, str_prop, u64_prop, valid_block_path,
    },
};

const IF_GROUP: &str = "org.freedesktop.UDisks2.VolumeGroup";
const IF_VOLUME: &str = "org.freedesktop.UDisks2.LogicalVolume";
pub const PREFIX: &str = "/org/freedesktop/UDisks2/lvm2/";

fn safe(path: &str) -> bool {
    path.starts_with(PREFIX)
        && path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '/'))
        && !path.contains("//")
        && !path.ends_with('/')
}

/// Whether `path` is the object of a volume group, for what is sent back to UDisks2.
pub fn is_group_path(path: &str) -> bool {
    safe(path) && !path[PREFIX.len()..].contains('/')
}

/// Whether `path` is the object of a logical volume.
pub fn is_volume_path(path: &str) -> bool {
    safe(path) && path[PREFIX.len()..].matches('/').count() == 1
}

fn volume(path: &str, ifs: &Interfaces, blocks: &Blocks) -> Option<(String, Lv)> {
    let p: &Properties = ifs.get(IF_VOLUME)?;
    let group = obj_prop(p, "VolumeGroup")?;
    let face = obj_prop(p, "BlockDevice")
        .filter(|b| valid_block_path(b))
        .and_then(|b| {
            blocks
                .get(&b)
                .map(|block| (block.path.clone(), block.device.clone()))
        });
    Some((
        group,
        Lv {
            path: path.to_owned(),
            name: str_prop(p, "Name"),
            uuid: str_prop(p, "UUID"),
            size: u64_prop(p, "Size").unwrap_or(0),
            active: bool_prop(p, "Active"),
            kind: str_prop(p, "Type"),
            device: face.as_ref().map(|(_, d)| d.clone()).unwrap_or_default(),
            face: face.map(|(path, _)| path),
        },
    ))
}

fn group(path: &str, ifs: &Interfaces, blocks: &Blocks, volumes: &[(String, Lv)]) -> Option<Vg> {
    let p = ifs.get(IF_GROUP)?;
    let mut devices: Vec<Pv> = blocks
        .0
        .iter()
        .filter(|b| b.lvm_group.as_deref() == Some(path))
        .map(|b| Pv {
            block: b.path.clone(),
            device: b.device.clone(),
            size: b.size,
            free: b.pv_free,
        })
        .collect();
    devices.truncate(MAX_ITEMS);
    let mut mine: Vec<Lv> = volumes
        .iter()
        .filter(|(group, _)| group == path)
        .map(|(_, lv)| lv.clone())
        .collect();
    mine.sort_by(|a, b| a.name.cmp(&b.name));
    mine.truncate(MAX_ITEMS);
    Some(Vg {
        path: path.to_owned(),
        name: str_prop(p, "Name"),
        uuid: str_prop(p, "UUID"),
        size: u64_prop(p, "Size").unwrap_or(0),
        free: u64_prop(p, "FreeSize").unwrap_or(0),
        missing: p
            .get("MissingPhysicalVolumes")
            .and_then(|v| Vec::<String>::try_from(v.clone()).ok())
            .map_or(0, |list| u32::try_from(list.len()).unwrap_or(u32::MAX)),
        devices,
        volumes: mine,
    })
}

pub fn snapshot(objects: &Objects) -> Snapshot {
    let blocks = Blocks::of(objects);
    let volumes: Vec<(String, Lv)> = objects
        .iter()
        .filter(|(path, _)| is_volume_path(path.as_str()))
        .filter_map(|(path, ifs)| volume(path.as_str(), ifs, &blocks))
        .collect();
    let mut groups: Vec<Vg> = objects
        .iter()
        .filter(|(path, _)| is_group_path(path.as_str()))
        .filter_map(|(path, ifs)| group(path.as_str(), ifs, &blocks, &volumes))
        .collect();
    groups.sort_by(|a, b| a.name.cmp(&b.name).then(a.path.cmp(&b.path)));
    groups.truncate(MAX_GROUPS);
    Snapshot { groups, blocks }
}

#[cfg(test)]
mod tests;
