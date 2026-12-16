//! Converts the objects of UDisks2 into the arrays of a [`Snapshot`].

use zbus::{OwnedObjectPath, OwnedVariant};

use super::model::{Array, MAX_ARRAYS, MAX_MEMBERS, Member, Snapshot};
use crate::{
    blocks::Blocks,
    props::{
        Interfaces, Objects, Properties, bool_prop, f64_prop, str_prop, u32_prop, u64_prop,
        valid_block_path, valid_raid_path,
    },
};

const IF_RAID: &str = "org.freedesktop.UDisks2.MDRaid";

pub(crate) type Active = Vec<(
    OwnedObjectPath,
    i32,
    Vec<String>,
    u64,
    std::collections::HashMap<String, OwnedVariant>,
)>;

/// A fraction of work done, 0 to 1, as thousandths; what is not a fraction is nothing.
fn permille(done: Option<f64>) -> u16 {
    match done {
        Some(d) if d.is_finite() => (d.clamp(0.0, 1.0) * 1000.0).round() as u16,
        _ => 0,
    }
}

fn members(p: &Properties, blocks: &Blocks) -> Vec<Member> {
    let Some(active) = p
        .get("ActiveDevices")
        .and_then(|v| Active::try_from(v.clone()).ok())
    else {
        return vec![];
    };
    active
        .into_iter()
        .take(MAX_MEMBERS)
        .map(|(block, slot, states, errors, _)| {
            let path = block.as_str();
            let known = blocks.get(path).filter(|_| valid_block_path(path));
            Member {
                block: known.map(|b| b.path.clone()),
                device: known.map_or_else(|| "?".to_owned(), |b| b.device.clone()),
                slot,
                states: states.iter().map(|s| crate::props::clean(s)).collect(),
                read_errors: errors,
            }
        })
        .collect()
}

fn parse(path: &str, ifs: &Interfaces, blocks: &Blocks) -> Option<Array> {
    let p = ifs.get(IF_RAID)?;
    let face = blocks.face_of(path);
    Some(Array {
        path: path.to_owned(),
        name: str_prop(p, "Name"),
        uuid: str_prop(p, "UUID"),
        level: str_prop(p, "Level"),
        size: u64_prop(p, "Size").unwrap_or(0),
        running: bool_prop(p, "Running"),
        degraded: u32_prop(p, "Degraded").unwrap_or(0),
        devices: u32_prop(p, "NumDevices").unwrap_or(0),
        sync_action: str_prop(p, "SyncAction"),
        sync_permille: permille(f64_prop(p, "SyncCompleted")),
        face: face.map(|b| b.path.clone()),
        device: face.map(|b| b.device.clone()).unwrap_or_default(),
        members: members(p, blocks),
    })
}

pub fn snapshot(objects: &Objects) -> Snapshot {
    let blocks = Blocks::of(objects);
    let mut arrays: Vec<Array> = objects
        .iter()
        .filter(|(path, _)| valid_raid_path(path.as_str()))
        .filter_map(|(path, ifs)| parse(path.as_str(), ifs, &blocks))
        .collect();
    arrays.sort_by(|a, b| a.name.cmp(&b.name).then(a.path.cmp(&b.path)));
    arrays.truncate(MAX_ARRAYS);
    Snapshot { arrays, blocks }
}

/// Whether `path` is the object of an array, for what is sent back to UDisks2.
pub fn is_array_path(path: &str) -> bool {
    valid_raid_path(path) && obj_prop_ok(path)
}

fn obj_prop_ok(path: &str) -> bool {
    !path.contains("..")
        && path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_'))
}

#[cfg(test)]
mod tests;
