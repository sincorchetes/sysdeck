//! The checks made against a fresh reading right before a change is asked of UDisks2: what
//! the user confirmed must still be what is changed.

use super::{Action, ArrayGuard, Trouble, fewest};
use crate::{
    candidates::{check_candidate, denial, pinned},
    raid::model::{Array, Snapshot},
    safety,
};

fn other(text: &str) -> Trouble {
    Trouble::Other(text.to_owned())
}

fn live<'a>(snapshot: &'a Snapshot, array: &str) -> Result<&'a Array, Trouble> {
    snapshot
        .array(array)
        .ok_or_else(|| other("the array is not there any more; aborted"))
}

fn same_array(live: &Array, guard: &ArrayGuard) -> Result<(), Trouble> {
    if live.uuid == guard.uuid && live.level == guard.level {
        Ok(())
    } else {
        Err(other("the array is not the one that was shown; aborted"))
    }
}

/// An array that is running must not be in use when it is stopped or deleted.
fn check_idle(snapshot: &Snapshot, array: &Array) -> Result<(), Trouble> {
    match &array.face {
        Some(face) => safety::check_free(&snapshot.blocks, face).map_err(denial),
        None => Ok(()),
    }
}

pub fn needs_fresh(action: &Action) -> bool {
    !matches!(action, Action::Start { .. })
}

pub fn verify(snapshot: &Snapshot, action: &Action) -> Result<(), Trouble> {
    match action {
        Action::Start { array } => live(snapshot, array).map(|_| ()),
        Action::Stop { array } => check_idle(snapshot, live(snapshot, array)?),
        Action::Sync { array, .. } => {
            if live(snapshot, array)?.running {
                Ok(())
            } else {
                Err(other("the array is not running; aborted"))
            }
        }
        Action::AddMember { array, member } => {
            if !live(snapshot, array)?.running {
                return Err(other("the array is not running; aborted"));
            }
            check_candidate(&snapshot.blocks, pinned(&snapshot.blocks, member)?)
        }
        Action::RemoveMember { array, block } => {
            let array = live(snapshot, array)?;
            let member = array
                .members
                .iter()
                .find(|m| m.block.as_deref() == Some(block.as_str()))
                .ok_or_else(|| other("it is not a member any more; aborted"))?;
            if member.is_spare() || member.is_faulty() {
                Ok(())
            } else {
                Err(other(
                    "only a spare or a failed device can be taken out; refused",
                ))
            }
        }
        Action::Create {
            level,
            chunk_kib,
            members,
            ..
        } => {
            let fewest =
                fewest(level).ok_or_else(|| other("that level is not offered; refused"))?;
            if members.len() < fewest {
                return Err(other(
                    "there are not enough devices for that level; refused",
                ));
            }
            if level == "raid1" && *chunk_kib != 0 {
                return Err(other("a mirror takes no chunk size; refused"));
            }
            for pin in members {
                check_candidate(&snapshot.blocks, pinned(&snapshot.blocks, pin)?)?;
            }
            let mut seen: Vec<&str> = members.iter().map(|m| m.block.as_str()).collect();
            seen.sort_unstable();
            seen.dedup();
            if seen.len() == members.len() {
                Ok(())
            } else {
                Err(other("a device was chosen twice; refused"))
            }
        }
        Action::Delete { array, guard } => {
            let live = live(snapshot, array)?;
            same_array(live, guard)?;
            check_idle(snapshot, live)
        }
    }
}
