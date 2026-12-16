//! Converts the objects of UDisks2 into the Btrfs filesystems of a [`Snapshot`].

use std::collections::HashMap;

use super::model::{Fs, MAX_DEVICES, MAX_FILESYSTEMS, MAX_SUBVOLUMES, Member, Snapshot, Subvolume};
use crate::{
    blocks::{Block, Blocks},
    props::{Interfaces, Objects, clean, str_prop, u64_prop},
};

const IF_BTRFS: &str = "org.freedesktop.UDisks2.Filesystem.BTRFS";

/// The subvolumes `GetSubvolumes` said of a filesystem, bounded and cleaned. What the system
/// says of a path is text of the system, not ours.
pub fn subvolumes(said: Vec<(u64, u64, String)>) -> Vec<Subvolume> {
    let mut found: Vec<Subvolume> = said
        .into_iter()
        .take(MAX_SUBVOLUMES)
        .map(|(id, parent, path)| Subvolume {
            id,
            parent,
            path: clean(&path),
        })
        .collect();
    found.sort_by(|a, b| a.path.cmp(&b.path).then(a.id.cmp(&b.id)));
    found
}

fn fs(
    block: &Block,
    ifs: &Interfaces,
    blocks: &Blocks,
    subs: &HashMap<String, Vec<Subvolume>>,
) -> Option<Fs> {
    let p = ifs.get(IF_BTRFS)?;
    let mut members: Vec<Member> = blocks
        .0
        .iter()
        .filter(|b| b.btrfs && !block.uuid.is_empty() && b.uuid == block.uuid)
        .map(|b| Member {
            block: b.path.clone(),
            device: b.device.clone(),
            size: b.size,
        })
        .collect();
    members.truncate(MAX_DEVICES);
    Some(Fs {
        block: block.path.clone(),
        device: block.device.clone(),
        label: str_prop(p, "label"),
        uuid: block.uuid.clone(),
        members,
        used: u64_prop(p, "used").unwrap_or(0),
        mounts: block.mounts.clone(),
        subvolumes: subs.get(&block.path).cloned().unwrap_or_default(),
    })
}

/// The paths of the blocks that are mounted Btrfs filesystems, whose subvolumes are asked for.
pub fn mounted(objects: &Objects) -> Vec<String> {
    let blocks = Blocks::of(objects);
    filesystems(&blocks, objects, &HashMap::new())
        .into_iter()
        .filter(Fs::is_mounted)
        .map(|fs| fs.block)
        .collect()
}

/// One filesystem for each uuid: the first block of it that has the interface.
fn filesystems(
    blocks: &Blocks,
    objects: &Objects,
    subs: &HashMap<String, Vec<Subvolume>>,
) -> Vec<Fs> {
    let mut found: Vec<Fs> = Vec::new();
    for block in blocks.0.iter().filter(|b| b.btrfs) {
        let Some(ifs) = objects
            .iter()
            .find(|(path, _)| path.as_str() == block.path)
            .map(|(_, ifs)| ifs)
        else {
            continue;
        };
        if found
            .iter()
            .any(|f| !block.uuid.is_empty() && f.uuid == block.uuid)
        {
            continue;
        }
        found.extend(fs(block, ifs, blocks, subs));
    }
    found.sort_by(|a, b| a.label.cmp(&b.label).then(a.device.cmp(&b.device)));
    found.truncate(MAX_FILESYSTEMS);
    found
}

pub fn snapshot(objects: &Objects, subs: &HashMap<String, Vec<Subvolume>>) -> Snapshot {
    let blocks = Blocks::of(objects);
    let filesystems = filesystems(&blocks, objects, subs);
    Snapshot {
        filesystems,
        blocks,
    }
}

#[cfg(test)]
mod tests;
