//! Anti-TOCTOU re-validation against a fresh `GetManagedObjects` snapshot right before `Bus::act`
//! sends a state-changing or destructive D-Bus call to UDisks2.

use super::{Action, TargetGuard, Trouble};
use crate::{
    model::{Block, Snapshot},
    safety::{self, Denial},
};

pub(super) fn needs_fresh_guard(action: &Action) -> bool {
    matches!(
        action,
        Action::Unmount { .. }
            | Action::Lock { .. }
            | Action::PowerOff { .. }
            | Action::CreateTable { .. }
            | Action::Format { .. }
            | Action::CreatePartition { .. }
            | Action::DeletePartition { .. }
            | Action::ResizePartition { .. }
    )
}

pub(super) fn verify_fresh(snapshot: &Snapshot, action: &Action) -> Result<(), Trouble> {
    match action {
        Action::Unmount { block } => {
            let live = live_block(snapshot, block)?;
            safety::check_unmount(live).map_err(denial_trouble)
        }
        Action::Lock { block } => {
            let live = live_block(snapshot, block)?;
            safety::check_lock(snapshot, live).map_err(denial_trouble)
        }
        Action::PowerOff { drive } => {
            let live = snapshot
                .drive(drive)
                .ok_or_else(|| Trouble::Other("drive is no longer present".into()))?;
            safety::check_power_off(snapshot, live).map_err(denial_trouble)
        }
        Action::CreateTable { disk, guard, .. } => {
            let live = guarded_block(snapshot, disk, guard)?;
            safety::check_new_table(snapshot, live).map_err(denial_trouble)
        }
        Action::Format { block, guard, .. } => {
            let live = guarded_block(snapshot, block, guard)?;
            safety::check_format(snapshot, live).map_err(denial_trouble)
        }
        Action::DeletePartition { partition, guard } => {
            let live = guarded_block(snapshot, partition, guard)?;
            safety::check_delete_partition(snapshot, live).map_err(denial_trouble)
        }
        Action::ResizePartition {
            partition,
            new_size,
            guard,
            ..
        } => {
            let live = guarded_block(snapshot, partition, guard)?;
            safety::check_resize(snapshot, live, Some(*new_size)).map_err(denial_trouble)?;
            let max = snapshot.max_resize_of(live);
            (*new_size <= max)
                .then_some(())
                .ok_or_else(|| Trouble::Other("free space after partition shrank; aborted".into()))
        }
        Action::CreatePartition {
            disk, offset, size, ..
        } => {
            let live_disk = live_block(snapshot, disk)?;
            safety::check_create_partition(snapshot, disk, *offset, *size)
                .map_err(denial_trouble)?;
            let end = offset
                .checked_add(*size)
                .ok_or_else(|| Trouble::Other("partition span overflowed; aborted".into()))?;
            let fits = snapshot
                .gaps_of(live_disk)
                .iter()
                .any(|g| *offset >= g.offset && end <= g.offset.saturating_add(g.size));
            fits.then_some(())
                .ok_or_else(|| Trouble::Other("free space changed before creation; aborted".into()))
        }
        _ => Ok(()),
    }
}

fn live_block<'a>(snapshot: &'a Snapshot, path: &str) -> Result<&'a Block, Trouble> {
    snapshot
        .block(path)
        .ok_or_else(|| Trouble::Other("block device is no longer present".into()))
}

fn guarded_block<'a>(
    snapshot: &'a Snapshot,
    path: &str,
    guard: &TargetGuard,
) -> Result<&'a Block, Trouble> {
    let live = live_block(snapshot, path)?;
    if !guard.matches(live) {
        return Err(Trouble::Other(
            "device identity changed while waiting for confirmation; aborted".into(),
        ));
    }
    Ok(live)
}

fn denial_trouble(denial: Denial) -> Trouble {
    let msg = match denial {
        Denial::CriticalMount => "target now holds a critical system mount; aborted",
        Denial::InUse => "target became mounted, active swap or unlocked; aborted",
        Denial::ReadOnly => "target became read-only; aborted",
        Denial::MbrLimit => "MBR partition limit reached; aborted",
        Denial::CannotShrinkXfs => "XFS filesystem cannot shrink; aborted",
        _ => "target state no longer permits this operation; aborted",
    };
    Trouble::Other(msg.into())
}
