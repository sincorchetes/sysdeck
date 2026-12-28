//! What `zfs` prints, read **strictly**: the commands are asked for the machine-readable form (`-H -p`)
//! with the columns that are read, and anything that does not fit exactly is an error and is never
//! guessed at. What comes from outside is bounded before it is read, and a line that is not ours is
//! never a reason to act.

use sysdeck_backup_snap::{PREFIX, RunId};

use crate::snapshot::{SnapRef, Snapshot};

/// The properties that `inspection` reads, in the order that it reads them.
pub(crate) const PROPERTIES: &str = "type,guid,available,canmount,encryption,keystatus";
/// The most that a command may print and be read.
pub const MOST_OUTPUT: usize = 4 * 1024 * 1024;
/// The most lines of a listing.
pub const MOST_LINES: usize = 100_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseError {
    /// More than is read.
    TooMuch,
    /// It is not in the form that was asked for.
    Malformed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanMount {
    On,
    Noauto,
    Off,
}

/// What a dataset is, as one live read shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Inspection {
    /// A file system; not a volume (`zvol`) or anything else.
    pub filesystem: bool,
    pub guid: u64,
    /// Bytes that can still be written.
    pub available: u64,
    pub canmount: CanMount,
    pub encrypted: bool,
    /// Its key is loaded (always `false` for a dataset that is not encrypted).
    pub key_loaded: bool,
}

/// A number as `-p` prints it: digits and nothing else.
fn number(text: &str) -> Result<u64, ParseError> {
    if text.is_empty() || text.len() > 20 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ParseError::Malformed);
    }
    text.parse().map_err(|_| ParseError::Malformed)
}

fn bounded(text: &str) -> Result<(), ParseError> {
    if text.len() > MOST_OUTPUT {
        Err(ParseError::TooMuch)
    } else {
        Ok(())
    }
}

/// The answer to `Call::inspect`: one line for each property asked, in the order asked.
pub fn inspection(text: &str) -> Result<Inspection, ParseError> {
    bounded(text)?;
    let wanted: Vec<&str> = PROPERTIES.split(',').collect();
    let mut values = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() != wanted.len() {
        return Err(ParseError::Malformed);
    }
    for (line, name) in lines.iter().zip(&wanted) {
        let (property, value) = line.split_once('\t').ok_or(ParseError::Malformed)?;
        if property != *name || value.contains('\t') || value.is_empty() {
            return Err(ParseError::Malformed);
        }
        values.push(value);
    }
    let [kind, guid, available, canmount, encryption, keystatus] = values[..] else {
        return Err(ParseError::Malformed);
    };
    let encrypted = encryption != "off";
    let key_loaded = match (encrypted, keystatus) {
        (true, "available") => true,
        (true, "unavailable") | (false, "-") => false,
        _ => return Err(ParseError::Malformed),
    };
    Ok(Inspection {
        filesystem: kind == "filesystem",
        guid: number(guid)?,
        available: number(available)?,
        // A volume has no `canmount` (`-`): it is refused as not a file system before that matters.
        canmount: match (canmount, kind == "filesystem") {
            ("on", _) => CanMount::On,
            ("noauto", _) => CanMount::Noauto,
            ("off", _) => CanMount::Off,
            ("-", false) => CanMount::Off,
            _ => return Err(ParseError::Malformed),
        },
        encrypted,
        key_loaded,
    })
}

/// The snapshots of one dataset: **ours** (the name has our exact shape and the marker is the run in
/// its name) and how many only look like ours. The snapshots of anybody else are not there.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Listing {
    pub ours: Vec<SnapRef>,
    pub lookalikes: u32,
}

/// The answer to `Call::ours`: `name`, `guid` and the marker, a tab between, one snapshot a line.
pub fn listing(text: &str) -> Result<Listing, ParseError> {
    bounded(text)?;
    let mut listing = Listing::default();
    for (n, line) in text.lines().enumerate() {
        if n >= MOST_LINES {
            return Err(ParseError::TooMuch);
        }
        let columns: Vec<&str> = line.split('\t').collect();
        let [name, guid, marker] = columns[..] else {
            return Err(ParseError::Malformed);
        };
        let guid = number(guid)?;
        let Some((_, short)) = name.rsplit_once('@') else {
            return Err(ParseError::Malformed);
        };
        if !short.starts_with(PREFIX) {
            continue;
        }
        match Snapshot::parse(name) {
            Ok(snapshot) if RunId::parse(marker).ok() == Some(snapshot.run()) => {
                listing.ours.push(SnapRef { snapshot, guid });
            }
            _ => listing.lookalikes = listing.lookalikes.saturating_add(1),
        }
    }
    Ok(listing)
}

/// The answer to `Call::holds`: the tags, one hold a line (`name`, `tag`, time).
pub fn holds(text: &str) -> Result<Vec<String>, ParseError> {
    bounded(text)?;
    let mut tags = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if n >= MOST_LINES {
            return Err(ParseError::TooMuch);
        }
        let columns: Vec<&str> = line.split('\t').collect();
        let [_, tag, _] = columns[..] else {
            return Err(ParseError::Malformed);
        };
        tags.push(tag.to_owned());
    }
    Ok(tags)
}
