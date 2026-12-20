//! The eight requests. A file system is named by its UUID, a subvolume by its path in it, and a snapshot
//! by the file system, a name of ours and **the identity that was seen** (its `id`, its `uuid` and its
//! `parent`), so that the class acts on **that** snapshot and on no other that has the name. The place
//! of the top level of a run is a plain path, and the class holds it to its own folder.

use std::path::{Path, PathBuf};

use sysdeck_backup_btrfs::{Pin, SnapRef, SubvolUuid};
use sysdeck_backup_snap::{FsUuid, RunId, SnapshotName, SubvolumePath};

use crate::{
    error::WireError,
    fields::{self, Line},
    server::Class,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BtrfsRequest {
    Inspect {
        top: PathBuf,
        fs: FsUuid,
        subvolume: SubvolumePath,
    },
    Create {
        top: PathBuf,
        fs: FsUuid,
        subvolume: SubvolumePath,
        pin: Pin,
        name: SnapshotName,
    },
    Destroy {
        top: PathBuf,
        snap: SnapRef,
    },
    Ours {
        top: PathBuf,
        fs: FsUuid,
    },
    MountTop {
        fs: FsUuid,
        at: PathBuf,
    },
    MountSnapshot {
        top: PathBuf,
        snap: SnapRef,
        at: PathBuf,
    },
    Unmount(PathBuf),
    Mounted(PathBuf),
}

pub(super) fn fs_uuid(value: &str) -> Result<FsUuid, WireError> {
    FsUuid::new(value).map_err(|_| WireError::Malformed("a file system uuid"))
}

pub(super) fn subvol_uuid(value: &str) -> Result<SubvolUuid, WireError> {
    SubvolUuid::new(value).map_err(|_| WireError::Malformed("a subvolume uuid"))
}

fn subvolume(value: &str) -> Result<SubvolumePath, WireError> {
    SubvolumePath::new(value).map_err(|_| WireError::Malformed("a subvolume path"))
}

pub(super) fn run_id(value: &str) -> Result<RunId, WireError> {
    RunId::parse(value).map_err(|_| WireError::Malformed("a run id"))
}

pub(super) fn snap(line: &mut Line<'_>) -> Result<SnapRef, WireError> {
    Ok(SnapRef {
        fs: fs_uuid(line.take("fs")?)?,
        name: fields::snapshot(line.take("name")?)?,
        id: fields::number(line.take("id")?)?,
        uuid: subvol_uuid(line.take("uuid")?)?,
        parent: subvol_uuid(line.take("parent")?)?,
    })
}

/// `fs= name= id= uuid= parent=`, after the verb.
pub(super) fn snap_text(verb: &str, snap: &SnapRef) -> String {
    format!(
        "{verb} fs={} name={} id={} uuid={} parent={}",
        snap.fs,
        snap.name.as_str(),
        snap.id,
        snap.uuid,
        snap.parent
    )
}

fn path_text(path: &Path) -> Result<&str, WireError> {
    fields::plain_text(path).ok_or(WireError::Malformed("a plain absolute path"))
}

impl BtrfsRequest {
    pub fn verb(&self) -> &'static str {
        match self {
            Self::Inspect { .. } => "binspect",
            Self::Create { .. } => "bcreate",
            Self::Destroy { .. } => "bdestroy",
            Self::Ours { .. } => "bours",
            Self::MountTop { .. } => "bmounttop",
            Self::MountSnapshot { .. } => "bmountsnap",
            Self::Unmount(_) => "bunmount",
            Self::Mounted(_) => "bmounted",
        }
    }

    /// Mounting is the job of `btrfs-mount` and nothing else is.
    pub fn class(&self) -> Class {
        match self {
            Self::MountTop { .. }
            | Self::MountSnapshot { .. }
            | Self::Unmount(_)
            | Self::Mounted(_) => Class::BtrfsMount,
            _ => Class::BtrfsSnapshot,
        }
    }

    /// The line, with its end of line.
    pub fn encode(&self) -> Result<String, WireError> {
        let text = match self {
            Self::Inspect { top, fs, subvolume } => format!(
                "binspect top={} fs={fs} subvolume={subvolume}",
                path_text(top)?
            ),
            Self::Create {
                top,
                fs,
                subvolume,
                pin,
                name,
            } => format!(
                "bcreate top={} fs={fs} subvolume={subvolume} id={} uuid={} name={}",
                path_text(top)?,
                pin.id,
                pin.uuid,
                name.as_str()
            ),
            Self::Destroy { top, snap } => {
                format!("{} top={}", snap_text("bdestroy", snap), path_text(top)?)
            }
            Self::Ours { top, fs } => format!("bours top={} fs={fs}", path_text(top)?),
            Self::MountTop { fs, at } => format!("bmounttop fs={fs} at={}", path_text(at)?),
            Self::MountSnapshot { top, snap, at } => format!(
                "{} top={} at={}",
                snap_text("bmountsnap", snap),
                path_text(top)?,
                path_text(at)?
            ),
            Self::Unmount(at) => format!("bunmount at={}", path_text(at)?),
            Self::Mounted(dir) => format!("bmounted dir={}", path_text(dir)?),
        };
        Ok(text + "\n")
    }

    /// `text` has no end of line.
    pub fn decode(text: &str) -> Result<Self, WireError> {
        let mut line = Line::parse(text)?;
        let request = match line.verb {
            "binspect" => Self::Inspect {
                top: fields::plain_path(line.take("top")?)?,
                fs: fs_uuid(line.take("fs")?)?,
                subvolume: subvolume(line.take("subvolume")?)?,
            },
            "bcreate" => Self::Create {
                top: fields::plain_path(line.take("top")?)?,
                fs: fs_uuid(line.take("fs")?)?,
                subvolume: subvolume(line.take("subvolume")?)?,
                pin: Pin {
                    id: fields::number(line.take("id")?)?,
                    uuid: subvol_uuid(line.take("uuid")?)?,
                },
                name: fields::snapshot(line.take("name")?)?,
            },
            "bdestroy" => {
                let snap = snap(&mut line)?;
                Self::Destroy {
                    snap,
                    top: fields::plain_path(line.take("top")?)?,
                }
            }
            "bours" => Self::Ours {
                top: fields::plain_path(line.take("top")?)?,
                fs: fs_uuid(line.take("fs")?)?,
            },
            "bmounttop" => Self::MountTop {
                fs: fs_uuid(line.take("fs")?)?,
                at: fields::plain_path(line.take("at")?)?,
            },
            "bmountsnap" => {
                let snap = snap(&mut line)?;
                Self::MountSnapshot {
                    snap,
                    top: fields::plain_path(line.take("top")?)?,
                    at: fields::plain_path(line.take("at")?)?,
                }
            }
            "bunmount" => Self::Unmount(fields::plain_path(line.take("at")?)?),
            "bmounted" => Self::Mounted(fields::plain_path(line.take("dir")?)?),
            _ => return Err(WireError::Malformed("a verb of the protocol")),
        };
        line.end()?;
        Ok(request)
    }
}
