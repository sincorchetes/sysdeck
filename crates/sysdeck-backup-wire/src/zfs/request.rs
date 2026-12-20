//! The eight requests. A dataset is a `ZfsName` and a snapshot is its dataset, a name of ours and the
//! guid that was seen, so that the class acts on **that** snapshot and on no other that has the name.

use std::path::PathBuf;

use sysdeck_backup_snap::{SnapshotName, ZfsName};
use sysdeck_backup_zfs::{SnapRef, Snapshot};

use crate::{
    error::WireError,
    fields::{self, Line},
    server::Class,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZfsRequest {
    Inspect(ZfsName),
    Create {
        dataset: ZfsName,
        name: SnapshotName,
    },
    Hold(SnapRef),
    Release(SnapRef),
    Destroy(SnapRef),
    Ours(ZfsName),
    Mount {
        snap: SnapRef,
        at: PathBuf,
    },
    Unmount(PathBuf),
}

pub(super) fn dataset(value: &str) -> Result<ZfsName, WireError> {
    ZfsName::new(value).map_err(|_| WireError::Malformed("a dataset"))
}

fn snap(line: &mut Line<'_>) -> Result<SnapRef, WireError> {
    let dataset = dataset(line.take("dataset")?)?;
    let name = fields::snapshot(line.take("name")?)?;
    let guid = fields::number(line.take("guid")?)?;
    Ok(SnapRef {
        snapshot: Snapshot::new(dataset, name),
        guid,
    })
}

pub(super) fn snap_text(verb: &str, snap: &SnapRef) -> String {
    format!(
        "{verb} dataset={} name={} guid={}",
        snap.snapshot.dataset(),
        snap.snapshot.name(),
        snap.guid
    )
}

fn path_text(path: &std::path::Path) -> Result<&str, WireError> {
    fields::plain_text(path).ok_or(WireError::Malformed("a plain absolute path"))
}

impl ZfsRequest {
    pub fn verb(&self) -> &'static str {
        match self {
            Self::Inspect(_) => "zinspect",
            Self::Create { .. } => "zcreate",
            Self::Hold(_) => "zhold",
            Self::Release(_) => "zrelease",
            Self::Destroy(_) => "zdestroy",
            Self::Ours(_) => "zours",
            Self::Mount { .. } => "zmount",
            Self::Unmount(_) => "zunmount",
        }
    }

    /// Mounting is the job of `zfs-mount` and nothing else is.
    pub fn class(&self) -> Class {
        match self {
            Self::Mount { .. } | Self::Unmount(_) => Class::ZfsMount,
            _ => Class::ZfsSnapshot,
        }
    }

    /// The line, with its end of line.
    pub fn encode(&self) -> Result<String, WireError> {
        let text = match self {
            Self::Inspect(d) => format!("zinspect dataset={d}"),
            Self::Create { dataset, name } => format!("zcreate dataset={dataset} name={name}"),
            Self::Hold(s) => snap_text("zhold", s),
            Self::Release(s) => snap_text("zrelease", s),
            Self::Destroy(s) => snap_text("zdestroy", s),
            Self::Ours(d) => format!("zours dataset={d}"),
            Self::Mount { snap, at } => {
                format!("{} at={}", snap_text("zmount", snap), path_text(at)?)
            }
            Self::Unmount(at) => format!("zunmount at={}", path_text(at)?),
        };
        Ok(text + "\n")
    }

    /// `text` has no end of line.
    pub fn decode(text: &str) -> Result<Self, WireError> {
        let mut line = Line::parse(text)?;
        let request = match line.verb {
            "zinspect" => Self::Inspect(dataset(line.take("dataset")?)?),
            "zcreate" => Self::Create {
                dataset: dataset(line.take("dataset")?)?,
                name: fields::snapshot(line.take("name")?)?,
            },
            "zhold" => Self::Hold(snap(&mut line)?),
            "zrelease" => Self::Release(snap(&mut line)?),
            "zdestroy" => Self::Destroy(snap(&mut line)?),
            "zours" => Self::Ours(dataset(line.take("dataset")?)?),
            "zmount" => {
                let snap = snap(&mut line)?;
                Self::Mount {
                    snap,
                    at: fields::plain_path(line.take("at")?)?,
                }
            }
            "zunmount" => Self::Unmount(fields::plain_path(line.take("at")?)?),
            _ => return Err(WireError::Malformed("a verb of the protocol")),
        };
        line.end()?;
        Ok(request)
    }
}
