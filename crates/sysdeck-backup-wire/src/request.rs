//! The requests, one line each. They are the calls of `SnapshotRunner` and `Inventory`; nothing
//! that is free text crosses: names are names, a size is a number, and the options of a mount are
//! not sent at all, only the file system, from which the server makes them itself.

use std::path::PathBuf;

use sysdeck_backup_snap::{FsKind, LvRef, LvmName, Plan, SnapRef};

use crate::{
    error::WireError,
    fields::{self, Line},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Inspect(LvRef),
    Create(Plan),
    Activate(SnapRef),
    Mount {
        snap: SnapRef,
        fs: FsKind,
        at: PathBuf,
    },
    Usage(SnapRef),
    Unmount(PathBuf),
    Remove(SnapRef),
    List,
    Find {
        vg: LvmName,
        lv: LvmName,
    },
}

fn fs_name(fs: FsKind) -> &'static str {
    match fs {
        FsKind::Ext4 => "ext4",
        FsKind::Xfs => "xfs",
    }
}

fn snap(line: &mut Line<'_>) -> Result<SnapRef, WireError> {
    Ok(SnapRef {
        vg: fields::name(line.take("vg")?)?,
        name: fields::snapshot(line.take("name")?)?,
        uuid: fields::uuid(line.take("uuid")?)?,
    })
}

fn snap_text(verb: &str, s: &SnapRef) -> String {
    format!("{verb} vg={} name={} uuid={}", s.vg, s.name, s.uuid)
}

fn path_text(path: &std::path::Path) -> Result<&str, WireError> {
    fields::plain_text(path).ok_or(WireError::Malformed("a plain absolute path"))
}

impl Request {
    pub fn verb(&self) -> &'static str {
        match self {
            Self::Inspect(_) => "inspect",
            Self::Create(_) => "create",
            Self::Activate(_) => "activate",
            Self::Mount { .. } => "mount",
            Self::Usage(_) => "usage",
            Self::Unmount(_) => "unmount",
            Self::Remove(_) => "remove",
            Self::List => "list",
            Self::Find { .. } => "find",
        }
    }

    /// The line, with its end of line.
    pub fn encode(&self) -> Result<String, WireError> {
        let text = match self {
            Self::Inspect(o) => format!("inspect vg={} lv={} uuid={}", o.vg, o.lv, o.uuid),
            Self::Create(p) => {
                let size = p.size.map_or("-".to_owned(), |bytes| bytes.to_string());
                let o = &p.origin;
                format!(
                    "create vg={} lv={} uuid={} name={} size={size}",
                    o.vg, o.lv, o.uuid, p.name
                )
            }
            Self::Activate(s) => snap_text("activate", s),
            Self::Mount { snap, fs, at } => {
                let base = snap_text("mount", snap);
                format!("{base} fs={} at={}", fs_name(*fs), path_text(at)?)
            }
            Self::Usage(s) => snap_text("usage", s),
            Self::Unmount(at) => format!("unmount at={}", path_text(at)?),
            Self::Remove(s) => snap_text("remove", s),
            Self::List => "list".to_owned(),
            Self::Find { vg, lv } => format!("find vg={vg} lv={lv}"),
        };
        Ok(text + "\n")
    }

    /// `line` has no end of line.
    pub fn decode(text: &str) -> Result<Self, WireError> {
        let mut line = Line::parse(text)?;
        let request = match line.verb {
            "inspect" => Self::Inspect(LvRef {
                vg: fields::name(line.take("vg")?)?,
                lv: fields::name(line.take("lv")?)?,
                uuid: fields::uuid(line.take("uuid")?)?,
            }),
            "create" => Self::Create(Plan {
                origin: LvRef {
                    vg: fields::name(line.take("vg")?)?,
                    lv: fields::name(line.take("lv")?)?,
                    uuid: fields::uuid(line.take("uuid")?)?,
                },
                name: fields::snapshot(line.take("name")?)?,
                size: match line.take("size")? {
                    "-" => None,
                    other => Some(fields::number(other)?),
                },
            }),
            "activate" => Self::Activate(snap(&mut line)?),
            "mount" => {
                let snap = snap(&mut line)?;
                let fs = match line.take("fs")? {
                    "ext4" => FsKind::Ext4,
                    "xfs" => FsKind::Xfs,
                    _ => return Err(WireError::Malformed("a file system is ext4 or xfs")),
                };
                Self::Mount {
                    snap,
                    fs,
                    at: fields::plain_path(line.take("at")?)?,
                }
            }
            "usage" => Self::Usage(snap(&mut line)?),
            "unmount" => Self::Unmount(fields::plain_path(line.take("at")?)?),
            "remove" => Self::Remove(snap(&mut line)?),
            "list" => Self::List,
            "find" => Self::Find {
                vg: fields::name(line.take("vg")?)?,
                lv: fields::name(line.take("lv")?)?,
            },
            _ => return Err(WireError::Malformed("a verb of the protocol")),
        };
        line.end()?;
        Ok(request)
    }
}
