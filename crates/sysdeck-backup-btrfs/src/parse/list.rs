//! The answer to `subvolume list -u -q -R`: one subvolume a line,
//! `ID 256 gen 10 top level 5 parent_uuid <uuid|-> received_uuid <uuid|-> uuid <uuid> path <path>`, the
//! paths from the top level. **Every** subvolume is there: `list -o` only gives the ones directly
//! below a path, and a subvolume inside another inside the source would be missed.

use super::{MOST_LINES, ParseError, bounded, number, uuid_or_none};
use crate::SubvolUuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub id: u64,
    pub parent: Option<SubvolUuid>,
    pub received: Option<SubvolUuid>,
    pub uuid: SubvolUuid,
    /// From the top level; it is not text that we made, and may be anything but empty.
    pub path: String,
}

pub fn listing(text: &str) -> Result<Vec<Listed>, ParseError> {
    bounded(text)?;
    let mut found = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if n >= MOST_LINES {
            return Err(ParseError::TooMuch);
        }
        found.push(one(line)?);
    }
    Ok(found)
}

fn one(line: &str) -> Result<Listed, ParseError> {
    // The path is what follows ` path `, spaces and all; what is before it is words.
    let (head, path) = line.split_once(" path ").ok_or(ParseError::Malformed)?;
    if path.is_empty() {
        return Err(ParseError::Malformed);
    }
    let words: Vec<&str> = head.split_whitespace().collect();
    let [
        "ID",
        id,
        "gen",
        gen_,
        "top",
        "level",
        top,
        "parent_uuid",
        parent,
        "received_uuid",
        received,
        "uuid",
        uuid,
    ] = words[..]
    else {
        return Err(ParseError::Malformed);
    };
    number(gen_)?;
    number(top)?;
    Ok(Listed {
        id: number(id)?,
        parent: uuid_or_none(parent)?,
        received: uuid_or_none(received)?,
        uuid: uuid_or_none(uuid)?.ok_or(ParseError::Malformed)?,
        path: path.to_owned(),
    })
}
