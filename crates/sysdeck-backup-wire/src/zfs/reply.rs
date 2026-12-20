//! The replies of the classes of ZFS, written and read as strictly as the requests. A failure is
//! `ERR kind` (the closed list of `RunnerError`, the same words as for LVM) and nothing else.

use sysdeck_backup_zfs::{CanMount, Inspection, SnapRef, Snapshot};

use super::request::{dataset, snap_text};
use crate::{
    error::WireError,
    fields::{self, Line},
    reply::{Outcome, open, without_body},
};

/// The most snapshots of ours that a dataset can have and be listed: more is not a dataset of backups,
/// and is a failure and not a long reply.
pub const MAX_OURS: usize = 256;
/// The longest row: `SNAP dataset=<255> name=<45> guid=<20>` and its end of line, with some room.
const MAX_SNAP_ROW: usize = 352;
/// A reply is never longer than this; exactly this long is valid and one byte more is not.
pub const MAX_ZFS_REPLY: usize = "OK count=257\n".len() + (MAX_OURS + 1) * MAX_SNAP_ROW;

pub fn inspection(found: &Inspection) -> String {
    let canmount = match found.canmount {
        CanMount::On => "on",
        CanMount::Noauto => "noauto",
        CanMount::Off => "off",
    };
    format!(
        "OK filesystem={} guid={} available={} canmount={canmount} encrypted={} key={}\n",
        u8::from(found.filesystem),
        found.guid,
        found.available,
        u8::from(found.encrypted),
        u8::from(found.key_loaded)
    )
}

pub fn snapshot(made: &SnapRef) -> String {
    let text = snap_text("OK", made);
    // `OK` takes the same fields as a request of a snapshot.
    text + "\n"
}

pub fn ours(items: &[SnapRef]) -> String {
    let rows: String = items
        .iter()
        .map(|item| snap_text("SNAP", item) + "\n")
        .collect();
    format!("OK count={}\n{rows}", items.len())
}

pub fn decode_inspection(text: &str) -> Result<Outcome<Inspection>, WireError> {
    let reply = match open(text)? {
        Err(why) => return Ok(Err(why)),
        Ok(reply) => reply,
    };
    let mut line = without_body(reply)?;
    let found = Inspection {
        filesystem: fields::flag(line.take("filesystem")?)?,
        guid: fields::number(line.take("guid")?)?,
        available: fields::number(line.take("available")?)?,
        canmount: match line.take("canmount")? {
            "on" => CanMount::On,
            "noauto" => CanMount::Noauto,
            "off" => CanMount::Off,
            _ => return Err(WireError::Malformed("canmount is on, noauto or off")),
        },
        encrypted: fields::flag(line.take("encrypted")?)?,
        key_loaded: fields::flag(line.take("key")?)?,
    };
    line.end()?;
    Ok(Ok(found))
}

fn read_snap(line: &mut Line<'_>) -> Result<SnapRef, WireError> {
    let dataset = dataset(line.take("dataset")?)?;
    let name = fields::snapshot(line.take("name")?)?;
    let guid = fields::number(line.take("guid")?)?;
    Ok(SnapRef {
        snapshot: Snapshot::new(dataset, name),
        guid,
    })
}

pub fn decode_snapshot(text: &str) -> Result<Outcome<SnapRef>, WireError> {
    let reply = match open(text)? {
        Err(why) => return Ok(Err(why)),
        Ok(reply) => reply,
    };
    let mut line = without_body(reply)?;
    let made = read_snap(&mut line)?;
    line.end()?;
    Ok(Ok(made))
}

pub fn decode_ours(text: &str) -> Result<Outcome<Vec<SnapRef>>, WireError> {
    let reply = match open(text)? {
        Err(why) => return Ok(Err(why)),
        Ok(reply) => reply,
    };
    let mut head = reply.head;
    let count = usize::try_from(fields::number(head.take("count")?)?)
        .ok()
        .filter(|count| *count <= MAX_OURS)
        .ok_or(WireError::Malformed("more snapshots than the bound"))?;
    head.end()?;
    if reply.body.len() != count {
        return Err(WireError::Malformed("the count is the number of rows"));
    }
    let mut rows = Vec::with_capacity(count);
    for row in &reply.body {
        let mut line = Line::parse(row)?;
        if line.verb != "SNAP" {
            return Err(WireError::Malformed("a row is SNAP"));
        }
        rows.push(read_snap(&mut line)?);
        line.end()?;
    }
    Ok(Ok(rows))
}
