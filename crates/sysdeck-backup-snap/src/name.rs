//! Names, ids and stamps: what reaches the layer from outside, or becomes part of what it makes.
//! A snapshot is ours only if its name has this exact shape **and** it carries [`TAG`].

use std::fmt;

use crate::error::SnapError;

const MAX_LVM_NAME: usize = 128;
const STAMP_LEN: usize = 16;
const ID_LEN: usize = 16;
const LAST_YEAR: u64 = 9999;
/// Every snapshot of ours starts with this.
pub const PREFIX: &str = "sysdeck-bak-";
/// The LV tag the sweep goes by, besides the name.
pub const TAG: &str = "sysdeck_backup";

/// A volume group or logical volume name, as LVM allows it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LvmName(String);

impl LvmName {
    pub fn new(text: &str) -> Result<Self, SnapError> {
        if text.is_empty() || text.len() > MAX_LVM_NAME {
            return Err(SnapError::Invalid("a name is 1 to 128 characters"));
        }
        if !text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+_.-".contains(c))
        {
            return Err(SnapError::Invalid(
                "a name has letters, digits and + _ . - only",
            ));
        }
        if text.starts_with('-') || text == "." || text == ".." {
            return Err(SnapError::Invalid(
                "a name does not start with - and is not . or ..",
            ));
        }
        Ok(Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for LvmName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The id of one run: 16 lowercase hex digits, also the name of its folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RunId(u64);

impl RunId {
    pub fn new(number: u64) -> Self {
        Self(number)
    }

    pub fn parse(text: &str) -> Result<Self, SnapError> {
        let hex = |c: char| c.is_ascii_digit() || ('a'..='f').contains(&c);
        if text.len() != ID_LEN || !text.chars().all(hex) {
            return Err(SnapError::Invalid("a run id is 16 lowercase hex digits"));
        }
        u64::from_str_radix(text, 16)
            .map(Self)
            .map_err(|_| SnapError::Invalid("a run id is 16 lowercase hex digits"))
    }
}

impl fmt::Display for RunId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:016x}", self.0)
    }
}

/// `sysdeck-bak-<UTC time>-<run id>`, for example `sysdeck-bak-20261219T133000Z-00000000000000ab`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SnapshotName {
    text: String,
    run: RunId,
}

impl SnapshotName {
    pub fn new(unix_seconds: u64, run: RunId) -> Result<Self, SnapError> {
        let text = format!("{PREFIX}{}-{run}", stamp(unix_seconds)?);
        Ok(Self { text, run })
    }

    /// Accepts the exact shape only: a name that merely starts like ours is not ours.
    pub fn parse(text: &str) -> Result<Self, SnapError> {
        let invalid = SnapError::Invalid("not the name of a snapshot of ours");
        let rest = text.strip_prefix(PREFIX).ok_or(invalid)?;
        let (time, id) = rest.split_once('-').ok_or(invalid)?;
        let digit = |i: usize| time.as_bytes().get(i).is_some_and(u8::is_ascii_digit);
        let shaped = time.len() == STAMP_LEN
            && (0..8).chain(9..15).all(digit)
            && time.as_bytes().get(8) == Some(&b'T')
            && time.as_bytes().get(15) == Some(&b'Z');
        if !shaped {
            return Err(invalid);
        }
        let run = RunId::parse(id).map_err(|_| invalid)?;
        Ok(Self {
            text: text.to_owned(),
            run,
        })
    }

    pub fn run(&self) -> RunId {
        self.run
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }
}

impl fmt::Display for SnapshotName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// The year, the month and the day of a count of days since 1970, by the civil-from-days
/// algorithm. Each step is checked: `None` is a date that does not fit in the numbers.
fn civil(days: u64) -> Option<(u64, u64, u64)> {
    let z = days.checked_add(719_468)?;
    let era = z / 146_097;
    let day_of_era = z % 146_097;
    let year_of_era = day_of_era
        .checked_sub(day_of_era / 1460)?
        .checked_add(day_of_era / 36_524)?
        .checked_sub(day_of_era / 146_096)?
        / 365;
    let days_before = year_of_era
        .checked_mul(365)?
        .checked_add(year_of_era / 4)?
        .checked_sub(year_of_era / 100)?;
    let day_of_year = day_of_era.checked_sub(days_before)?;
    let month_index = day_of_year.checked_mul(5)?.checked_add(2)? / 153;
    let days_of_months = month_index.checked_mul(153)?.checked_add(2)? / 5;
    let day = day_of_year.checked_sub(days_of_months)?.checked_add(1)?;
    let month = if month_index < 10 {
        month_index.checked_add(3)?
    } else {
        month_index.checked_sub(9)?
    };
    let year = era
        .checked_mul(400)?
        .checked_add(year_of_era)?
        .checked_add(u64::from(month <= 2))?;
    Some((year, month, day))
}

/// `YYYYMMDDTHHMMSSZ`.
fn stamp(unix_seconds: u64) -> Result<String, SnapError> {
    let past = SnapError::Invalid("the time is past the year 9999");
    let (year, month, day) = civil(unix_seconds / 86_400).ok_or(past)?;
    if year > LAST_YEAR {
        return Err(past);
    }
    let seconds = unix_seconds % 86_400;
    let (hour, minute, second) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    Ok(format!(
        "{year:04}{month:02}{day:02}T{hour:02}{minute:02}{second:02}Z"
    ))
}
