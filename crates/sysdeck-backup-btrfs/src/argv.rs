//! The commands, as a **closed grammar**: each is built here from values that were checked when they
//! were made (`FsUuid`, `SubvolumePath`, `SnapshotName`, an id), and nothing else is ever an argument.
//! No shell is involved; there is no `-R` of a delete, no way to write to a subvolume, and no snapshot
//! that is not read-only. The program is a `Tool` that the layer that runs it resolves to a path of
//! its own.

use std::path::Path;

use sysdeck_backup_snap::{FsUuid, SnapError, SnapshotName, SubvolumePath};

/// The folder of our snapshots, at the top level of a file system. It begins with a dot: no source
/// can ever be named like it.
pub const DIR: &str = ".sysdeck-backup";
/// How the top level is mounted: whole (`subvolid=5`), and nothing that runs, makes a device or
/// obeys a bit of mode.
pub const TOP_OPTIONS: &str = "subvolid=5,nosuid,nodev,noexec";
/// How a snapshot is mounted, besides its `subvolid`: read-only, with the same restrictions.
pub const MOUNT_OPTIONS: &str = "ro,nosuid,nodev,noexec";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Btrfs,
    Mount,
    Umount,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub tool: Tool,
    pub args: Vec<String>,
}

fn btrfs(args: &[&str], path: &Path) -> Result<Call, SnapError> {
    let mut all: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    all.push(place(path)?);
    Ok(Call {
        tool: Tool::Btrfs,
        args: all,
    })
}

/// `top/<subvolume>`: a path inside a mounted top level.
pub fn inside(top: &Path, subvolume: &SubvolumePath) -> std::path::PathBuf {
    top.join(subvolume.as_str())
}

/// `top/.sysdeck-backup/<name>`.
pub fn ours(top: &Path, name: &SnapshotName) -> std::path::PathBuf {
    top.join(DIR).join(name.as_str())
}

impl Call {
    /// Every subvolume of the file system, with its UUIDs: `ID n gen n top level n parent_uuid … uuid … path …`.
    pub fn list(top: &Path) -> Result<Self, SnapError> {
        btrfs(&["subvolume", "list", "-u", "-q", "-R"], top)
    }

    /// One subvolume, as the person reads it.
    pub fn show(path: &Path) -> Result<Self, SnapError> {
        btrfs(&["subvolume", "show"], path)
    }

    /// Which file system is mounted at `top`: `Label: … uuid: …`.
    pub fn fs_show(top: &Path) -> Result<Self, SnapError> {
        btrfs(&["filesystem", "show"], top)
    }

    /// The disks of the file system `fs`, mounted or not: `filesystem show <uuid>`.
    pub fn fs_devices(fs: &FsUuid) -> Self {
        Self {
            tool: Tool::Btrfs,
            args: vec!["filesystem".into(), "show".into(), fs.to_string()],
        }
    }

    pub fn usage(top: &Path) -> Result<Self, SnapError> {
        btrfs(&["filesystem", "usage", "-b"], top)
    }

    /// A read-only snapshot of `source` named `dest`, which must **not** be there: `btrfs` makes it
    /// inside a folder that is.
    pub fn snapshot(source: &Path, dest: &Path) -> Result<Self, SnapError> {
        Ok(Self {
            tool: Tool::Btrfs,
            args: vec![
                "subvolume".into(),
                "snapshot".into(),
                "-r".into(),
                place(source)?,
                place(dest)?,
            ],
        })
    }

    /// **One** subvolume, never a tree.
    pub fn delete(path: &Path) -> Result<Self, SnapError> {
        btrfs(&["subvolume", "delete"], path)
    }

    pub fn mount_top(fs: &FsUuid, at: &Path) -> Result<Self, SnapError> {
        Ok(Self {
            tool: Tool::Mount,
            args: vec![
                "-t".into(),
                "btrfs".into(),
                "-o".into(),
                TOP_OPTIONS.into(),
                format!("UUID={fs}"),
                place(at)?,
            ],
        })
    }

    pub fn mount_snapshot(fs: &FsUuid, id: u64, at: &Path) -> Result<Self, SnapError> {
        Ok(Self {
            tool: Tool::Mount,
            args: vec![
                "-t".into(),
                "btrfs".into(),
                "-o".into(),
                format!("{MOUNT_OPTIONS},subvolid={id}"),
                format!("UUID={fs}"),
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
        .ok_or(SnapError::Invalid("a place is an absolute plain path"))?;
    Ok(text.to_owned())
}
