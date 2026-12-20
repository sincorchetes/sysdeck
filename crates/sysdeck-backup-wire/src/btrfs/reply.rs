//! The replies of the classes of Btrfs, written and read as strictly as the requests. A failure is
//! `ERR kind` (the closed list of `RunnerError`, the same words as for LVM and ZFS) and nothing else.

use sysdeck_backup_btrfs::{Inspection, Mounted, SnapRef};

use super::request::{run_id, snap, snap_text, subvol_uuid};
use crate::{
    error::WireError,
    fields::{self, Line},
    reply::{Outcome, Reply, open, without_body},
};

/// The most snapshots of ours that a file system can have and be listed: more is not a file system of
/// backups, and is a failure and not a long reply.
pub const MAX_OURS: usize = 256;
/// The most mounts of runs that can be listed.
pub const MAX_MOUNTED: usize = 256;
/// The longest row: `SNAP fs=<36> name=<45> id=<20> uuid=<36> parent=<36>` or
/// `MNT run=<16> top=<1> at=<255>` and its end of line, with some room.
const MAX_ROW: usize = 352;
/// A reply is never longer than this; exactly this long is valid and one byte more is not.
pub const MAX_BTRFS_REPLY: usize = "OK count=257\n".len() + (MAX_OURS + 1) * MAX_ROW;

pub fn inspection(found: &Inspection) -> String {
    format!(
        "OK id={} uuid={} writable={} missing={} free={} unallocated={} metadata_free={} nested={} inside={}\n",
        found.id,
        found.uuid,
        u8::from(found.writable),
        found.missing,
        found.free,
        found.unallocated,
        found.metadata_free,
        found.nested,
        found.mounted_inside
    )
}

/// `OK` takes the same fields as a request of a snapshot.
pub fn snapshot(made: &SnapRef) -> String {
    snap_text("OK", made) + "\n"
}

pub fn ours(items: &[SnapRef]) -> String {
    let rows: String = items
        .iter()
        .map(|item| snap_text("SNAP", item) + "\n")
        .collect();
    format!("OK count={}\n{rows}", items.len())
}

pub fn mounted(items: &[Mounted]) -> Result<String, WireError> {
    let mut rows = String::new();
    for item in items {
        let at = fields::plain_text(&item.at).ok_or(WireError::Malformed("a plain path"))?;
        rows += &format!("MNT run={} top={} at={at}\n", item.run, u8::from(item.top));
    }
    Ok(format!("OK count={}\n{rows}", items.len()))
}

pub fn decode_inspection(text: &str) -> Result<Outcome<Inspection>, WireError> {
    let reply = match open(text)? {
        Err(why) => return Ok(Err(why)),
        Ok(reply) => reply,
    };
    let mut line = without_body(reply)?;
    let number = |line: &mut Line<'_>, key| fields::number(line.take(key)?);
    let found = Inspection {
        id: number(&mut line, "id")?,
        uuid: subvol_uuid(line.take("uuid")?)?,
        writable: fields::flag(line.take("writable")?)?,
        missing: number(&mut line, "missing")?,
        free: number(&mut line, "free")?,
        unallocated: number(&mut line, "unallocated")?,
        metadata_free: number(&mut line, "metadata_free")?,
        nested: u32::try_from(number(&mut line, "nested")?)
            .map_err(|_| WireError::Malformed("a count"))?,
        mounted_inside: u32::try_from(number(&mut line, "inside")?)
            .map_err(|_| WireError::Malformed("a count"))?,
    };
    line.end()?;
    Ok(Ok(found))
}

pub fn decode_snapshot(text: &str) -> Result<Outcome<SnapRef>, WireError> {
    let reply = match open(text)? {
        Err(why) => return Ok(Err(why)),
        Ok(reply) => reply,
    };
    let mut line = without_body(reply)?;
    let made = snap(&mut line)?;
    line.end()?;
    Ok(Ok(made))
}

/// The rows of a listing: `count` first, at most `most`, and as many rows as the count says.
fn rows<T>(
    reply: Reply<'_>,
    most: usize,
    row: impl Fn(&mut Line<'_>) -> Result<T, WireError>,
    verb: &str,
) -> Result<Vec<T>, WireError> {
    let mut head = reply.head;
    let count = usize::try_from(fields::number(head.take("count")?)?)
        .ok()
        .filter(|count| *count <= most)
        .ok_or(WireError::Malformed("more rows than the bound"))?;
    head.end()?;
    if reply.body.len() != count {
        return Err(WireError::Malformed("the count is the number of rows"));
    }
    let mut found = Vec::with_capacity(count);
    for text in &reply.body {
        let mut line = Line::parse(text)?;
        if line.verb != verb {
            return Err(WireError::Malformed("a row is of the verb of the listing"));
        }
        found.push(row(&mut line)?);
        line.end()?;
    }
    Ok(found)
}

pub fn decode_ours(text: &str) -> Result<Outcome<Vec<SnapRef>>, WireError> {
    let reply = match open(text)? {
        Err(why) => return Ok(Err(why)),
        Ok(reply) => reply,
    };
    rows(reply, MAX_OURS, snap, "SNAP").map(Ok)
}

pub fn decode_mounted(text: &str) -> Result<Outcome<Vec<Mounted>>, WireError> {
    let reply = match open(text)? {
        Err(why) => return Ok(Err(why)),
        Ok(reply) => reply,
    };
    let one = |line: &mut Line<'_>| -> Result<Mounted, WireError> {
        Ok(Mounted {
            run: run_id(line.take("run")?)?,
            top: fields::flag(line.take("top")?)?,
            at: fields::plain_path(line.take("at")?)?,
        })
    };
    rows(reply, MAX_MOUNTED, one, "MNT").map(Ok)
}
