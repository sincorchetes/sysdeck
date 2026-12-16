//! The checks made against a fresh reading right before a change is asked of UDisks2: what
//! the user confirmed must still be what is changed.

use super::{Action, Trouble};
use crate::{
    candidates::{check_candidate, denial, pinned},
    lvm::model::{Lv, Snapshot, Vg},
    safety,
};

/// Longest name of a group or a volume.
pub const MAX_NAME: usize = 64;

/// Whether `name` can name a group or a volume: letters, digits, `_`, `.`, `+` and `-`, not
/// starting with a sign and not `.` or `..`.
pub fn is_name(name: &str) -> bool {
    let first = name.chars().next();
    !name.is_empty()
        && name.chars().count() <= MAX_NAME
        && first.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '+' | '-'))
}

fn other(text: &str) -> Trouble {
    Trouble::Other(text.to_owned())
}

fn group<'a>(snapshot: &'a Snapshot, path: &str) -> Result<&'a Vg, Trouble> {
    snapshot
        .group(path)
        .ok_or_else(|| other("the volume group is not there any more; aborted"))
}

fn volume<'a>(snapshot: &'a Snapshot, path: &str) -> Result<(&'a Vg, &'a Lv), Trouble> {
    snapshot
        .volume(path)
        .ok_or_else(|| other("the volume is not there any more; aborted"))
}

fn plain<'a>(snapshot: &'a Snapshot, path: &str) -> Result<(&'a Vg, &'a Lv), Trouble> {
    let found = volume(snapshot, path)?;
    if found.1.is_plain() {
        Ok(found)
    } else {
        Err(other("only plain volumes are changed here; refused"))
    }
}

/// A volume that is active must not be in use when it is deactivated or deleted.
fn check_idle(snapshot: &Snapshot, lv: &Lv) -> Result<(), Trouble> {
    match &lv.face {
        Some(face) => safety::check_free(&snapshot.blocks, face).map_err(denial),
        None => Ok(()),
    }
}

fn check_size(size: u64, most: u64) -> Result<(), Trouble> {
    if size == 0 {
        Err(other("a size cannot be zero; refused"))
    } else if size > most {
        Err(other(
            "there is not that much free space in the group; refused",
        ))
    } else {
        Ok(())
    }
}

fn check_new_name(name: &str, taken: bool) -> Result<(), Trouble> {
    if !is_name(name) {
        Err(other(
            "that is not a name a volume or a group can have; refused",
        ))
    } else if taken {
        Err(other("there is already one with that name; refused"))
    } else {
        Ok(())
    }
}

fn check_create_group(
    snapshot: &Snapshot,
    name: &str,
    members: &[super::Pinned],
) -> Result<(), Trouble> {
    check_new_name(name, snapshot.groups.iter().any(|g| g.name == name))?;
    if members.is_empty() {
        return Err(other("a group needs at least one device; refused"));
    }
    let mut seen: Vec<&str> = members.iter().map(|m| m.block.as_str()).collect();
    seen.sort_unstable();
    seen.dedup();
    if seen.len() != members.len() {
        return Err(other("a device was chosen twice; refused"));
    }
    members
        .iter()
        .try_for_each(|pin| check_candidate(&snapshot.blocks, pinned(&snapshot.blocks, pin)?))
}

fn check_remove_device(
    snapshot: &Snapshot,
    vg: &str,
    block: &str,
    removing: bool,
) -> Result<(), Trouble> {
    let group = group(snapshot, vg)?;
    let pv = group
        .devices
        .iter()
        .find(|d| d.block == block)
        .ok_or_else(|| other("it is not a device of the group any more; aborted"))?;
    if !removing {
        let others: u64 = group
            .devices
            .iter()
            .filter(|d| d.block != block)
            .map(|d| d.free)
            .sum();
        return if pv.used() == 0 {
            Err(other(
                "nothing is kept on it: there is nothing to move; refused",
            ))
        } else if pv.used() > others {
            Err(other(
                "the other devices do not have room for what it keeps; refused",
            ))
        } else {
            Ok(())
        };
    }
    if pv.used() == 0 {
        Ok(())
    } else {
        Err(other("volumes keep data on it: move it off first; refused"))
    }
}

pub fn needs_fresh(_action: &Action) -> bool {
    true
}

pub fn verify(snapshot: &Snapshot, action: &Action) -> Result<(), Trouble> {
    match action {
        Action::CreateGroup { name, members } => check_create_group(snapshot, name, members),
        Action::DeleteGroup { group: path, guard } => {
            let live = group(snapshot, path)?;
            if live.uuid != guard.uuid {
                return Err(other("the group is not the one that was shown; aborted"));
            }
            live.volumes
                .iter()
                .try_for_each(|lv| check_idle(snapshot, lv))
        }
        Action::AddDevice {
            group: path,
            member,
        } => {
            group(snapshot, path)?;
            check_candidate(&snapshot.blocks, pinned(&snapshot.blocks, member)?)
        }
        Action::RemoveDevice { group, block } => check_remove_device(snapshot, group, block, true),
        Action::EmptyDevice { group, block } => check_remove_device(snapshot, group, block, false),
        Action::CreateVolume {
            group: path,
            name,
            size,
        } => {
            let live = group(snapshot, path)?;
            check_new_name(name, live.volumes.iter().any(|v| &v.name == name))?;
            check_size(*size, live.free)
        }
        Action::DeleteVolume {
            volume: path,
            guard,
        } => {
            let (_, lv) = plain(snapshot, path)?;
            if lv.uuid != guard.uuid {
                return Err(other("the volume is not the one that was shown; aborted"));
            }
            check_idle(snapshot, lv)
        }
        Action::GrowVolume {
            volume: path,
            new_size,
            filesystem,
            guard,
        } => {
            let (vg, lv) = plain(snapshot, path)?;
            if lv.uuid != guard.uuid {
                return Err(other("the volume is not the one that was shown; aborted"));
            }
            if *new_size <= lv.size {
                return Err(other(
                    "a volume is only made bigger here: making one smaller can destroy what is on it; refused",
                ));
            }
            check_size(new_size - lv.size, vg.free)?;
            if filesystem
                .as_ref()
                .is_some_and(|block| lv.face.as_ref() != Some(block))
            {
                return Err(other(
                    "the volume is not the same as when it was chosen; aborted",
                ));
            }
            Ok(())
        }
        Action::Activate { volume: path } => {
            let (_, lv) = plain(snapshot, path)?;
            if lv.active {
                Err(other("the volume is already active; aborted"))
            } else {
                Ok(())
            }
        }
        Action::Deactivate { volume: path } => {
            let (_, lv) = plain(snapshot, path)?;
            if !lv.active {
                return Err(other("the volume is not active; aborted"));
            }
            check_idle(snapshot, lv)
        }
        Action::Snapshot {
            volume: path,
            name,
            size,
        } => {
            let (vg, _) = plain(snapshot, path)?;
            check_new_name(name, vg.volumes.iter().any(|v| &v.name == name))?;
            check_size(*size, vg.free)
        }
    }
}
