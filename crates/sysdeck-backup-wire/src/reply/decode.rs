//! Reading a reply back: as strict as reading a request, and into the types of the model.

use std::path::PathBuf;

use sysdeck_backup_snap::{
    FsKind, Inspection, Layer, LvRef, MAX_SEEN, PoolUse, RunnerError, Seen, SnapRef, Usage,
};

use super::{ODD_PATH, Outcome};
use crate::{
    error::WireError,
    fields::{self, Line},
};

/// The lines of a reply, the first one as fields.
pub(crate) struct Reply<'a> {
    pub(crate) head: Line<'a>,
    pub(crate) body: Vec<&'a str>,
}

/// `Err(kind)` for `ERR`; the lines for `OK`.
pub(crate) fn open(text: &str) -> Result<Outcome<Reply<'_>>, WireError> {
    let body = text.strip_suffix('\n').ok_or(WireError::Trailing)?;
    let mut lines = body.split('\n');
    let first = lines.next().unwrap_or_default();
    if let Some(kind) = first.strip_prefix("ERR ") {
        if lines.next().is_some() {
            return Err(WireError::Trailing);
        }
        return Ok(Err(match kind {
            "failed" => RunnerError::Failed,
            "gone" => RunnerError::Gone,
            "busy" => RunnerError::Busy,
            "timedout" => RunnerError::TimedOut,
            _ => return Err(WireError::Malformed("a kind of error")),
        }));
    }
    let head = Line::parse(first)?;
    if head.verb != "OK" {
        return Err(WireError::Malformed("a reply is OK or ERR"));
    }
    Ok(Ok(Reply {
        head,
        body: lines.collect(),
    }))
}

pub(crate) fn without_body(reply: Reply<'_>) -> Result<Line<'_>, WireError> {
    if reply.body.is_empty() {
        Ok(reply.head)
    } else {
        Err(WireError::Trailing)
    }
}

pub fn decode_unit(text: &str) -> Result<Outcome<()>, WireError> {
    match open(text)? {
        Err(why) => Ok(Err(why)),
        Ok(reply) => without_body(reply)?.end().map(|()| Ok(())),
    }
}

fn level_or_none(value: &str) -> Result<Option<sysdeck_backup_snap::Tenths>, WireError> {
    if value == "-" {
        Ok(None)
    } else {
        fields::tenths(value).map(Some)
    }
}

pub fn decode_inspection(text: &str) -> Result<Outcome<Inspection>, WireError> {
    let reply = match open(text)? {
        Err(why) => return Ok(Err(why)),
        Ok(reply) => reply,
    };
    let mut line = without_body(reply)?;
    let at = LvRef {
        vg: fields::name(line.take("vg")?)?,
        lv: fields::name(line.take("lv")?)?,
        uuid: fields::uuid(line.take("uuid")?)?,
    };
    let bytes = fields::number(line.take("bytes")?)?;
    let fs = match line.take("fs")? {
        "ext4" => FsKind::Ext4,
        "xfs" => FsKind::Xfs,
        _ => return Err(WireError::Malformed("a file system is ext4 or xfs")),
    };
    let layer = match line.take("layer")? {
        "classic" => Layer::Classic,
        "thin" => Layer::Thin,
        _ => return Err(WireError::Malformed("a layer is classic or thin")),
    };
    let vg_free = fields::number(line.take("vg_free")?)?;
    let pool = match (
        level_or_none(line.take("data")?)?,
        level_or_none(line.take("meta")?)?,
    ) {
        (Some(data), Some(meta)) => Some(PoolUse { data, meta }),
        (None, None) => None,
        _ => return Err(WireError::Malformed("a pool has both numbers or none")),
    };
    line.end()?;
    Ok(Ok(Inspection {
        at,
        bytes,
        fs,
        layer,
        vg_free,
        pool,
    }))
}

pub fn decode_snap(text: &str) -> Result<Outcome<SnapRef>, WireError> {
    let reply = match open(text)? {
        Err(why) => return Ok(Err(why)),
        Ok(reply) => reply,
    };
    let mut line = without_body(reply)?;
    let made = SnapRef {
        vg: fields::name(line.take("vg")?)?,
        name: fields::snapshot(line.take("name")?)?,
        uuid: fields::uuid(line.take("uuid")?)?,
    };
    line.end()?;
    Ok(Ok(made))
}

pub fn decode_usage(text: &str) -> Result<Outcome<Usage>, WireError> {
    let reply = match open(text)? {
        Err(why) => return Ok(Err(why)),
        Ok(reply) => reply,
    };
    let mut line = without_body(reply)?;
    let now = match line.take("kind")? {
        "classic" => Usage::Classic {
            used: fields::tenths(line.take("used")?)?,
            invalid: fields::flag(line.take("invalid")?)?,
        },
        "thin" => Usage::Thin(PoolUse {
            data: fields::tenths(line.take("data")?)?,
            meta: fields::tenths(line.take("meta")?)?,
        }),
        _ => return Err(WireError::Malformed("a kind of usage")),
    };
    line.end()?;
    Ok(Ok(now))
}

fn decode_seen(text: &str) -> Result<Seen, WireError> {
    let mut line = Line::parse(text)?;
    if line.verb != "SEEN" {
        return Err(WireError::Malformed("a row is SEEN"));
    }
    let item = Seen {
        vg: fields::name(line.take("vg")?)?,
        lv: fields::name(line.take("lv")?)?,
        uuid: fields::uuid(line.take("uuid")?)?,
        tagged: fields::flag(line.take("tagged")?)?,
        mounted_at: match line.take("mount")? {
            "-" => None,
            "~" => Some(PathBuf::from(ODD_PATH)),
            other => Some(fields::plain_path(other)?),
        },
    };
    line.end()?;
    Ok(item)
}

pub fn decode_list(text: &str) -> Result<Outcome<Vec<Seen>>, WireError> {
    let reply = match open(text)? {
        Err(why) => return Ok(Err(why)),
        Ok(reply) => reply,
    };
    let mut head = reply.head;
    let count = usize::try_from(fields::number(head.take("count")?)?)
        .ok()
        .filter(|count| *count <= MAX_SEEN + 1)
        .ok_or(WireError::Malformed("more volumes than the bound"))?;
    head.end()?;
    if reply.body.len() != count {
        return Err(WireError::Malformed("the count is the number of rows"));
    }
    let rows: Result<Vec<_>, _> = reply.body.iter().map(|row| decode_seen(row)).collect();
    Ok(Ok(rows?))
}

pub fn decode_found(text: &str) -> Result<Outcome<Option<Seen>>, WireError> {
    let reply = match open(text)? {
        Err(why) => return Ok(Err(why)),
        Ok(reply) => reply,
    };
    let mut head = reply.head;
    let there = fields::flag(head.take("found")?)?;
    head.end()?;
    match (there, &reply.body[..]) {
        (false, []) => Ok(Ok(None)),
        (true, [row]) => Ok(Ok(Some(decode_seen(row)?))),
        _ => Err(WireError::Malformed(
            "a found volume has one row, none has no row",
        )),
    }
}
