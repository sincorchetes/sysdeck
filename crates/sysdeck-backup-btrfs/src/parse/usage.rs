//! The answer to `filesystem usage -b`: the numbers that say whether a snapshot can be made. A
//! snapshot costs **metadata**, and a file system that has no room left for a chunk of it fails there
//! even when it has room for data.

use super::{MOST_LINES, ParseError, bounded, number};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Usage {
    /// `Device missing:` (bytes): not zero when a disk of the file system is not there.
    pub missing: u64,
    /// `Device unallocated:`: what a new chunk can still be made of.
    pub unallocated: u64,
    /// `Free (estimated):`, the first number.
    pub free: u64,
    /// What the chunks of metadata have room for, all profiles together: `Size` less `Used`.
    pub metadata_free: u64,
}

pub fn usage(text: &str) -> Result<Usage, ParseError> {
    bounded(text)?;
    let (mut missing, mut unallocated, mut free) = (None, None, None);
    let (mut size, mut used, mut metadata) = (0u64, 0u64, false);
    for (n, line) in text.lines().enumerate() {
        if n >= MOST_LINES {
            return Err(ParseError::TooMuch);
        }
        let line = line.trim();
        if let Some(value) = line.strip_prefix("Device missing:") {
            missing = Some(number(value.trim())?);
        } else if let Some(value) = line.strip_prefix("Device unallocated:") {
            unallocated = Some(number(value.trim())?);
        } else if let Some(value) = line.strip_prefix("Free (estimated):") {
            let first = value
                .split_whitespace()
                .next()
                .ok_or(ParseError::Malformed)?;
            free = Some(number(first)?);
        } else if line.starts_with("Metadata,") {
            // `Metadata,RAID1: Size:53673984, Used:212992 (0.40%)`
            let (_, rest) = line.split_once(": Size:").ok_or(ParseError::Malformed)?;
            let (chunk, rest) = rest.split_once(", Used:").ok_or(ParseError::Malformed)?;
            let used_here = rest
                .split_whitespace()
                .next()
                .ok_or(ParseError::Malformed)?;
            size = size
                .checked_add(number(chunk)?)
                .ok_or(ParseError::Malformed)?;
            used = used
                .checked_add(number(used_here)?)
                .ok_or(ParseError::Malformed)?;
            metadata = true;
        }
    }
    let field = |value: Option<u64>| value.ok_or(ParseError::Malformed);
    if !metadata {
        return Err(ParseError::Malformed);
    }
    Ok(Usage {
        missing: field(missing)?,
        unallocated: field(unallocated)?,
        free: field(free)?,
        metadata_free: size.saturating_sub(used),
    })
}
