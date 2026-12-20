//! The commands, as a **closed grammar**: each is built here from values that were checked when they
//! were made (`ZfsName`, `Snapshot`, `RunId`), and nothing else is ever an argument. No shell is
//! involved, so no quoting is; no `-r`, `-R`, `-d` or `-f` of a destroy exists to be asked for; the
//! program is a `Tool` that the layer that runs it resolves to a path of its own.

use std::path::Path;

use sysdeck_backup_snap::{RunId, SnapError, ZfsName};

use crate::snapshot::Snapshot;

/// The user property that marks a snapshot as made by a run of ours.
pub const MARKER: &str = "org.sysdeck:backup";
/// The tag of the hold that keeps a snapshot from being destroyed while it is read.
pub const HOLD_TAG: &str = "sysdeck-backup";
/// How a snapshot is mounted: read-only, and nothing that runs or makes a device.
pub const MOUNT_OPTIONS: &str = "ro,nosuid,nodev,noexec";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Zfs,
    Mount,
    Umount,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub tool: Tool,
    pub args: Vec<String>,
}

fn zfs(args: &[&str], more: &[String]) -> Call {
    Call {
        tool: Tool::Zfs,
        args: args
            .iter()
            .map(|a| (*a).to_owned())
            .chain(more.iter().cloned())
            .collect(),
    }
}

impl Call {
    /// What the dataset is, in the order that `parse::inspection` reads it.
    pub fn inspect(dataset: &ZfsName) -> Self {
        zfs(
            &[
                "get",
                "-H",
                "-p",
                "-o",
                "property,value",
                crate::parse::PROPERTIES,
            ],
            &[dataset.to_string()],
        )
    }

    /// One snapshot, marked with the run that made it.
    pub fn create(snapshot: &Snapshot, run: RunId) -> Self {
        zfs(
            &["snapshot", "-o"],
            &[format!("{MARKER}={run}"), snapshot.to_string()],
        )
    }

    pub fn hold(snapshot: &Snapshot) -> Self {
        zfs(&["hold", HOLD_TAG], &[snapshot.to_string()])
    }

    pub fn release(snapshot: &Snapshot) -> Self {
        zfs(&["release", HOLD_TAG], &[snapshot.to_string()])
    }

    pub fn holds(snapshot: &Snapshot) -> Self {
        zfs(&["holds", "-H", "-p"], &[snapshot.to_string()])
    }

    /// **One** snapshot, never a dataset and never more than one.
    pub fn destroy(snapshot: &Snapshot) -> Self {
        zfs(&["destroy"], &[snapshot.to_string()])
    }

    /// The snapshots of one dataset, one level deep: name, guid and marker.
    pub fn ours(dataset: &ZfsName) -> Self {
        zfs(
            &["list", "-H", "-p", "-t", "snapshot", "-d", "1", "-o"],
            &[format!("name,guid,{MARKER}"), dataset.to_string()],
        )
    }

    /// `mount -t zfs -o ro,nosuid,nodev,noexec pool/ds@snap /run/…`; the place is absolute.
    pub fn mount(snapshot: &Snapshot, at: &Path) -> Result<Self, SnapError> {
        Ok(Self {
            tool: Tool::Mount,
            args: vec![
                "-t".into(),
                "zfs".into(),
                "-o".into(),
                MOUNT_OPTIONS.into(),
                snapshot.to_string(),
                place(at)?,
            ],
        })
    }

    pub fn unmount(at: &Path) -> Result<Self, SnapError> {
        Ok(Self {
            tool: Tool::Umount,
            args: vec![place(at)?],
        })
    }
}

/// An absolute path that is plain text: it cannot begin with `-`, and there is no `..` in it.
fn place(at: &Path) -> Result<String, SnapError> {
    let text = at
        .to_str()
        .filter(|t| t.starts_with('/') && !t.chars().any(char::is_control))
        .filter(|t| !t.split('/').any(|part| part == ".."))
        .ok_or(SnapError::Invalid(
            "a mount place is an absolute plain path",
        ))?;
    Ok(text.to_owned())
}
