//! The answer to `filesystem show` of a mounted path: its first line, `Label: <label>  uuid: <uuid>`,
//! says **which file system** is there. The label is anybody's text (it may say `uuid:` itself), so
//! the UUID is what follows the **last** `  uuid: `, at the end of the line.

use sysdeck_backup_snap::FsUuid;

use super::{MOST_LINES, ParseError, bounded};

pub fn fs_uuid(text: &str) -> Result<FsUuid, ParseError> {
    bounded(text)?;
    let first = text.lines().next().ok_or(ParseError::Malformed)?;
    if !first.starts_with("Label: ") {
        return Err(ParseError::Malformed);
    }
    let (_, uuid) = first.rsplit_once("  uuid: ").ok_or(ParseError::Malformed)?;
    FsUuid::new(uuid).map_err(|_| ParseError::Malformed)
}

/// The devices that a file system has, from `filesystem show <uuid>`: `\tdevid 1 size … used … path /dev/vdb`,
/// and `… path /dev/vdb MISSING` where the one that prints it cannot open the disk. **At least one**, and
/// each an absolute path: a file system with no device is not one that can be mounted, so it is an error
/// and never a file system with nothing mounted from it.
pub fn devices(text: &str) -> Result<Vec<String>, ParseError> {
    bounded(text)?;
    let mut lines = text.lines();
    if !lines
        .next()
        .is_some_and(|first| first.starts_with("Label: "))
    {
        return Err(ParseError::Malformed);
    }
    let mut found = Vec::new();
    for (n, line) in lines.enumerate() {
        if n >= MOST_LINES {
            return Err(ParseError::TooMuch);
        }
        let Some(rest) = line.strip_prefix("\tdevid ") else {
            continue;
        };
        let (_, path) = rest.split_once(" path ").ok_or(ParseError::Malformed)?;
        let path = path.strip_suffix(" MISSING").unwrap_or(path);
        if !path.starts_with('/') {
            return Err(ParseError::Malformed);
        }
        found.push(path.to_owned());
    }
    if found.is_empty() {
        return Err(ParseError::Malformed);
    }
    Ok(found)
}
