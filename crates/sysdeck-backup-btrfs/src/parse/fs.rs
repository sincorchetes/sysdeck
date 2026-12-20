//! The answer to `filesystem show` of a mounted path: its first line, `Label: <label>  uuid: <uuid>`,
//! says **which file system** is there. The label is anybody's text (it may say `uuid:` itself), so
//! the UUID is what follows the **last** `  uuid: `, at the end of the line.

use sysdeck_backup_snap::FsUuid;

use super::{ParseError, bounded};

pub fn fs_uuid(text: &str) -> Result<FsUuid, ParseError> {
    bounded(text)?;
    let first = text.lines().next().ok_or(ParseError::Malformed)?;
    if !first.starts_with("Label: ") {
        return Err(ParseError::Malformed);
    }
    let (_, uuid) = first.rsplit_once("  uuid: ").ok_or(ParseError::Malformed)?;
    FsUuid::new(uuid).map_err(|_| ParseError::Malformed)
}
