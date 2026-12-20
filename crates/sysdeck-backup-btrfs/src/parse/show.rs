//! The answer to `subvolume show`: the path, and then `Key: value` lines. Only what is acted on is
//! read, and **it has to be there and be well made**; the rest (times, generations, the list of
//! snapshots) is not looked at, but is bounded in lines.

use sysdeck_backup_snap::SnapError;

use super::{MOST_LINES, ParseError, bounded, number, uuid_or_none};
use crate::SubvolUuid;

/// `Flags:` is `-` or `readonly`, and nothing else was ever seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flags {
    None,
    ReadOnly,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Show {
    /// The path as `btrfs` says it, from the top level.
    pub path: String,
    pub uuid: SubvolUuid,
    pub parent: Option<SubvolUuid>,
    pub id: u64,
    pub flags: Flags,
    /// `Quota group:` says something else than `n/a`.
    pub quota: bool,
}

pub fn show(text: &str) -> Result<Show, ParseError> {
    bounded(text)?;
    let mut lines = text.lines();
    let path = lines
        .next()
        .filter(|p| !p.is_empty())
        .ok_or(ParseError::Malformed)?;
    let (mut name, mut uuid, mut parent, mut id, mut flags, mut quota) =
        (None, None, None, None, None, None);
    for (n, line) in lines.enumerate() {
        if n >= MOST_LINES {
            return Err(ParseError::TooMuch);
        }
        // A key is indented by **one tab** (a terminal shows it as eight spaces, which is not what
        // `btrfs` prints: found on the machine, `docs/design/backups.md`, "Btrfs, X4"); what is under
        // `Snapshot(s):` (the paths of other subvolumes, which are anybody's text) and the limits of a
        // quota group are indented by more.
        let Some(key_line) = line
            .strip_prefix('\t')
            .filter(|l| !l.starts_with([' ', '\t']))
        else {
            continue;
        };
        let Some((key, value)) = key_line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        // The first one of each key is the one: a repeated key is another list (the snapshots).
        match key {
            "Name" => name = name.or(Some(value)),
            "UUID" => uuid = uuid.or(Some(value)),
            "Parent UUID" => parent = parent.or(Some(value)),
            "Subvolume ID" => id = id.or(Some(value)),
            "Flags" => flags = flags.or(Some(value)),
            "Quota group" => quota = quota.or(Some(value)),
            _ => {}
        }
    }
    fn field(value: Option<&str>) -> Result<&str, ParseError> {
        value.ok_or(ParseError::Malformed)
    }
    let name = field(name)?;
    if name.is_empty() || (path.rsplit('/').next() != Some(name) && path != "/") {
        return Err(ParseError::Malformed);
    }
    let uuid = SubvolUuid::new(field(uuid)?).map_err(|_: SnapError| ParseError::Malformed)?;
    let flags = match field(flags)? {
        "-" => Flags::None,
        "readonly" => Flags::ReadOnly,
        _ => return Err(ParseError::Malformed),
    };
    Ok(Show {
        path: path.to_owned(),
        uuid,
        parent: uuid_or_none(field(parent)?)?,
        id: number(field(id)?)?,
        flags,
        quota: field(quota)? != "n/a",
    })
}
