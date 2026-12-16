//! The checks made against a fresh reading right before a change is asked of UDisks2: what
//! the user confirmed must still be what is changed.

use super::{Action, DATA_LEVELS, FsGuard, METADATA_LEVELS, Trouble, fewest};
use crate::{
    btrfs::model::{Fs, Snapshot},
    candidates::{check_candidate, pinned},
    safety::CRITICAL_MOUNTS,
};

/// Longest label and longest path of a subvolume.
pub const MAX_LABEL: usize = 64;
pub const MAX_PATH: usize = 200;

fn other(text: &str) -> Trouble {
    Trouble::Other(text.to_owned())
}

/// Whether `label` can be the label of a filesystem: not empty, no control characters.
pub fn is_label(label: &str) -> bool {
    !label.trim().is_empty()
        && label.chars().count() <= MAX_LABEL
        && !label.chars().any(char::is_control)
}

/// Whether `name` can be the place of a subvolume inside a filesystem: segments of letters,
/// digits and `. _ @ + -` joined by `/`, none of them `.` or `..`, so that it can never leave
/// the filesystem (UDisks2 joins it to the mount point as it is).
pub fn is_subvolume_path(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_PATH
        && name.split('/').all(|segment| {
            !segment.is_empty()
                && segment != "."
                && segment != ".."
                && segment
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '@' | '+' | '-'))
        })
}

/// The filesystem as it is now, if it is the one the user saw and it is mounted (UDisks2
/// reads and changes subvolumes through the mount).
fn live<'a>(snapshot: &'a Snapshot, block: &str, guard: &FsGuard) -> Result<&'a Fs, Trouble> {
    let fs = snapshot
        .fs(block)
        .ok_or_else(|| other("the filesystem is not there any more; aborted"))?;
    if fs.uuid != guard.uuid {
        return Err(other(
            "the filesystem is not the one that was shown; aborted",
        ));
    }
    if fs.is_mounted() {
        Ok(fs)
    } else {
        Err(other(
            "the filesystem is not mounted: mount it first; refused",
        ))
    }
}

/// What takes a subvolume or a device away is refused where the system stands.
fn check_not_system(fs: &Fs) -> Result<(), Trouble> {
    if fs
        .mounts
        .iter()
        .any(|m| CRITICAL_MOUNTS.contains(&m.as_str()))
    {
        Err(other("the system stands on this filesystem; refused"))
    } else {
        Ok(())
    }
}

fn check_create(
    snapshot: &Snapshot,
    label: &str,
    data: &str,
    metadata: &str,
    members: &[crate::candidates::Pinned],
) -> Result<(), Trouble> {
    if !is_label(label) {
        return Err(other("that is not a label a filesystem can have; refused"));
    }
    let (Some(for_data), Some(for_metadata)) = (
        fewest(&DATA_LEVELS, data),
        fewest(&METADATA_LEVELS, metadata),
    ) else {
        return Err(other("that level is not offered; refused"));
    };
    if members.len() < for_data.max(for_metadata) {
        return Err(other(
            "there are not enough devices for that level; refused",
        ));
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

pub fn needs_fresh(_action: &Action) -> bool {
    true
}

pub fn verify(snapshot: &Snapshot, action: &Action) -> Result<(), Trouble> {
    match action {
        Action::CreateFilesystem {
            label,
            data,
            metadata,
            members,
        } => check_create(snapshot, label, data, metadata, members),
        Action::AddDevice { fs, guard, member } => {
            live(snapshot, fs, guard)?;
            check_candidate(&snapshot.blocks, pinned(&snapshot.blocks, member)?)
        }
        Action::RemoveDevice { fs, guard, block } => {
            let live = live(snapshot, fs, guard)?;
            check_not_system(live)?;
            if live.members.len() < 2 {
                return Err(other("it is the only device of the filesystem; refused"));
            }
            if live.members.iter().any(|m| &m.block == block) {
                Ok(())
            } else {
                Err(other(
                    "it is not a device of the filesystem any more; aborted",
                ))
            }
        }
        Action::CreateSubvolume { fs, guard, name } => {
            let live = live(snapshot, fs, guard)?;
            if !is_subvolume_path(name) {
                return Err(other("that is not a place a subvolume can have; refused"));
            }
            if live.subvolumes.iter().any(|s| &s.path == name) {
                return Err(other("there is already a subvolume there; refused"));
            }
            Ok(())
        }
        Action::Snapshot {
            fs,
            guard,
            source,
            dest,
            ..
        } => {
            let live = live(snapshot, fs, guard)?;
            if !live
                .subvolumes
                .iter()
                .any(|s| s.id == source.id && s.path == source.path)
            {
                return Err(other(
                    "the subvolume is not the one that was shown; aborted",
                ));
            }
            if !is_subvolume_path(dest) {
                return Err(other("that is not a place a snapshot can have; refused"));
            }
            if live.subvolumes.iter().any(|s| &s.path == dest) {
                return Err(other("there is already a subvolume there; refused"));
            }
            Ok(())
        }
        Action::RemoveSubvolume {
            fs,
            guard,
            subvolume,
        } => {
            let live = live(snapshot, fs, guard)?;
            check_not_system(live)?;
            if live
                .subvolumes
                .iter()
                .any(|s| s.id == subvolume.id && s.path == subvolume.path)
            {
                Ok(())
            } else {
                Err(other(
                    "the subvolume is not the one that was shown; aborted",
                ))
            }
        }
        Action::SetLabel { fs, guard, label } => {
            let Some(found) = snapshot.fs(fs).filter(|f| f.uuid == guard.uuid) else {
                return Err(other(
                    "the filesystem is not the one that was shown; aborted",
                ));
            };
            // Found on a real UDisks2: `btrfs filesystem label` refuses a device that is mounted.
            if found.is_mounted() {
                return Err(other(
                    "the filesystem is mounted: Btrfs changes its label only when it is not, unmount it first; refused",
                ));
            }
            if is_label(label) {
                Ok(())
            } else {
                Err(other("that is not a label a filesystem can have; refused"))
            }
        }
    }
}
