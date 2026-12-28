//! What the class says when it is asked to list: the snapshots of the repository, and the entries of a
//! folder of one. A list is `OK count=N truncated=<0|1>` and then `N` rows; **every text in a row is
//! escaped** (`pct`) because it comes from the volume, and **every count and length is bounded** before
//! anything is allocated for it. A cut list says it was cut, so that nobody takes the part for the whole.

use crate::{
    error::WireError,
    fields::{self, Line},
    pct,
};

/// The most snapshots that one reply has (the newest); more is `truncated=1`.
pub const MAX_SNAPSHOTS: usize = 1_000;
/// The most entries of a folder that one reply has, the limit of the repository layer.
pub const MAX_ENTRIES: usize = 5_000;
/// Bytes of a name once decoded.
pub const MAX_NAME: usize = 1_024;
/// The longest row of snapshots there is, as a number that a test checks against the longest row that can
/// be made: `SNAP id=` and 64 digits, a time of 20, a host of `MAX_NAME` bytes all escaped (three bytes
/// each), `paths=` and a count of 20 digits, and a path as long as the host.
pub const MAX_SNAPSHOT_ROW: usize = 6_281;
/// The longest row of entries: the kind, a size of 20 digits, an id of 64, and a name all escaped.
pub const MAX_ENTRY_ROW: usize = 3_182;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Head {
    pub count: usize,
    pub truncated: bool,
    /// Entries of a folder that were left out because their name is not plain.
    pub hidden: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotRow {
    pub id: String,
    /// Seconds since the Unix epoch.
    pub time: i64,
    pub host: String,
    /// The first path that the snapshot was made of: the system backups have one.
    pub path: String,
    /// How many paths it has in all.
    pub paths: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    File,
    Folder,
    Link,
    Special,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeRow {
    pub kind: Kind,
    pub size: u64,
    /// What a restore of this entry is confirmed by; a link or a special file has none.
    pub id: Option<String>,
    pub name: String,
}

const KINDS: [(&str, Kind); 4] = [
    ("f", Kind::File),
    ("d", Kind::Folder),
    ("l", Kind::Link),
    ("s", Kind::Special),
];

fn hex64(value: &str) -> Result<String, WireError> {
    let plain = value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    plain
        .then(|| value.to_owned())
        .ok_or(WireError::Malformed("an id of 64 lowercase hex digits"))
}

pub fn encode_head(head: &Head, tree: bool) -> String {
    let flag = u8::from(head.truncated);
    if tree {
        format!(
            "OK count={} truncated={flag} hidden={}\n",
            head.count, head.hidden
        )
    } else {
        format!("OK count={} truncated={flag}\n", head.count)
    }
}

/// `text` has no end of line. `most` is the most rows that the kind of list may have.
pub fn decode_head(text: &str, tree: bool, most: usize) -> Result<Head, WireError> {
    let mut line = Line::parse(text)?;
    if line.verb != "OK" {
        return Err(WireError::Malformed("a reply is OK or ERR"));
    }
    let count = usize::try_from(fields::number(line.take("count")?)?)
        .ok()
        .filter(|count| *count <= most)
        .ok_or(WireError::TooLong)?;
    let truncated = fields::flag(line.take("truncated")?)?;
    let hidden = if tree {
        u32::try_from(fields::number(line.take("hidden")?)?)
            .map_err(|_| WireError::Malformed("a count"))?
    } else {
        0
    };
    line.end()?;
    Ok(Head {
        count,
        truncated,
        hidden,
    })
}

pub fn encode_snapshot(row: &SnapshotRow) -> String {
    format!(
        "SNAP id={} time={} host={} paths={} path={}\n",
        row.id,
        row.time,
        pct::encode(&row.host, false),
        row.paths,
        pct::encode(&row.path, true)
    )
}

pub fn decode_snapshot(text: &str) -> Result<SnapshotRow, WireError> {
    let mut line = Line::parse_with(text, MAX_SNAPSHOT_ROW)?;
    if line.verb != "SNAP" {
        return Err(WireError::Malformed("a row of snapshots"));
    }
    let id = hex64(line.take("id")?)?;
    let time = line.take("time")?;
    let time = time
        .parse::<i64>()
        .ok()
        .filter(|t| t.to_string() == time)
        .ok_or(WireError::Malformed("a time"))?;
    let host = pct::decode(line.take("host")?, false, MAX_NAME)?;
    let paths = usize::try_from(fields::number(line.take("paths")?)?)
        .map_err(|_| WireError::Malformed("a count"))?;
    let path = pct::decode(line.take("path")?, true, MAX_NAME)?;
    line.end()?;
    Ok(SnapshotRow {
        id,
        time,
        host,
        path,
        paths,
    })
}

pub fn encode_entry(row: &TreeRow) -> String {
    let kind = KINDS
        .iter()
        .find_map(|(word, kind)| (*kind == row.kind).then_some(*word))
        .unwrap_or("s");
    format!(
        "ENT kind={kind} size={} id={} name={}\n",
        row.size,
        row.id.as_deref().unwrap_or("-"),
        pct::encode(&row.name, false)
    )
}

pub fn decode_entry(text: &str) -> Result<TreeRow, WireError> {
    let mut line = Line::parse_with(text, MAX_ENTRY_ROW)?;
    if line.verb != "ENT" {
        return Err(WireError::Malformed("a row of entries"));
    }
    let kind = line.take("kind")?;
    let kind = KINDS
        .iter()
        .find_map(|(word, known)| (*word == kind).then_some(*known))
        .ok_or(WireError::Malformed("a kind of entry"))?;
    let size = fields::number(line.take("size")?)?;
    let id = match line.take("id")? {
        "-" => None,
        other => Some(hex64(other)?),
    };
    let name = pct::decode(line.take("name")?, false, MAX_NAME)?;
    line.end()?;
    Ok(TreeRow {
        kind,
        size,
        id,
        name,
    })
}

/// The snapshots that a reply holds, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Snapshots {
    pub rows: Vec<SnapshotRow>,
    pub truncated: bool,
}

/// The entries of one folder, as the repository layer lists them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Tree {
    pub rows: Vec<TreeRow>,
    pub truncated: bool,
    pub hidden: u32,
}

/// The longest reply to a list of snapshots, and to a list of entries: the head, and the most rows each
/// at its longest with its line break (a test checks them).
pub const MAX_SNAPSHOTS_REPLY: usize = 6_282_064;
pub const MAX_TREE_REPLY: usize = 15_915_064;

pub fn encode_snapshots(reply: &Result<Snapshots, crate::restore::RestoreFailure>) -> String {
    match reply {
        Err(why) => crate::restore::encode_failure(*why),
        Ok(list) => {
            let head = Head {
                count: list.rows.len(),
                truncated: list.truncated,
                hidden: 0,
            };
            let rows: String = list.rows.iter().map(encode_snapshot).collect();
            format!("{}{rows}", encode_head(&head, false))
        }
    }
}

pub fn encode_tree(reply: &Result<Tree, crate::restore::RestoreFailure>) -> String {
    match reply {
        Err(why) => crate::restore::encode_failure(*why),
        Ok(list) => {
            let head = Head {
                count: list.rows.len(),
                truncated: list.truncated,
                hidden: list.hidden,
            };
            let rows: String = list.rows.iter().map(encode_entry).collect();
            format!("{}{rows}", encode_head(&head, true))
        }
    }
}

/// The first line of a reply and the ones after it. They are the whole of it: each ends in a line
/// break, and nothing follows.
fn lines(text: &str) -> Result<(&str, Vec<&str>), WireError> {
    let body = text.strip_suffix('\n').ok_or(WireError::Trailing)?;
    let mut all = body.split('\n');
    // A text always has a first line, the whole of it when it has no line break.
    let first = all.next().unwrap_or(body);
    Ok((first, all.collect()))
}

/// A whole reply to the request for the snapshots.
pub fn decode_snapshots(
    text: &str,
) -> Result<Result<Snapshots, crate::restore::RestoreFailure>, WireError> {
    let (first, after) = lines(text)?;
    if let Some(failure) = crate::restore::decode_failure(first) {
        return if after.is_empty() {
            failure.map(Err)
        } else {
            Err(WireError::Trailing)
        };
    }
    let head = decode_head(first, false, MAX_SNAPSHOTS)?;
    if after.len() != head.count {
        return Err(WireError::Malformed("as many rows as were said"));
    }
    let rows = after
        .iter()
        .map(|row| decode_snapshot(row))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Ok(Snapshots {
        rows,
        truncated: head.truncated,
    }))
}

/// A whole reply to the request for the entries of a folder.
pub fn decode_tree(text: &str) -> Result<Result<Tree, crate::restore::RestoreFailure>, WireError> {
    let (first, after) = lines(text)?;
    if let Some(failure) = crate::restore::decode_failure(first) {
        return if after.is_empty() {
            failure.map(Err)
        } else {
            Err(WireError::Trailing)
        };
    }
    let head = decode_head(first, true, MAX_ENTRIES)?;
    if after.len() != head.count {
        return Err(WireError::Malformed("as many rows as were said"));
    }
    let rows = after
        .iter()
        .map(|row| decode_entry(row))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Ok(Tree {
        rows,
        truncated: head.truncated,
        hidden: head.hidden,
    }))
}
