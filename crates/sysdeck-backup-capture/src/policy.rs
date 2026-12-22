//! The policy of maintenance: a small file of root's, `/etc/sysdeck/backup-retention`, one
//! `key=value` a line (`#` starts a comment). Which snapshots are kept, and how much of the data
//! a check reads. It decides what is **deleted**, so it is read as strictly as everything else:
//! a key that is not known, one that is repeated, a value that is not plain digits or is over its
//! bound, and a policy that keeps nothing are errors, and then nothing is done.
//!
//! No file is no retention (nothing is ever forgotten by the schedule); a file that is there and
//! wrong stops maintenance before it touches anything.

use std::path::Path;

use sysdeck_backup_repo::{KeepPolicy, limits::MAX_KEEP};

use crate::{integrity::MAX_FILES, paths::small_file};

/// What maintenance is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Policy {
    /// Which snapshots stay; `None` forgets none.
    pub keep: Option<KeepPolicy>,
    /// The share of the packs that a check reads and verifies, 0 to 100; 0 checks the structure only.
    pub check_percent: u8,
    /// How many random files of the latest snapshot the restore test reads back, 0 to `MAX_FILES`;
    /// 0 does not run it.
    pub restore_files: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyError {
    Unreadable,
    Malformed(&'static str),
}

/// The text of the file, or the default when there is no file.
pub fn load(path: &Path) -> Result<Policy, PolicyError> {
    if !path.exists() {
        return Ok(Policy::default());
    }
    parse(&small_file(path).ok_or(PolicyError::Unreadable)?)
}

fn number(value: &str, most: u32) -> Result<u32, PolicyError> {
    let plain = !value.is_empty()
        && value.bytes().all(|b| b.is_ascii_digit())
        && (value == "0" || !value.starts_with('0'));
    value
        .parse::<u32>()
        .ok()
        .filter(|n| plain && *n <= most)
        .ok_or(PolicyError::Malformed(
            "a count is plain digits within its bound",
        ))
}

pub fn parse(text: &str) -> Result<Policy, PolicyError> {
    let mut counts = [None::<u32>; 5];
    let mut check = None;
    let mut restore = None;
    // Split on the end of line and nothing else: a carriage return is part of a value, which is refused.
    for line in text
        .split('\n')
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let (key, value) = line
            .split_once('=')
            .ok_or(PolicyError::Malformed("a line is key=value"))?;
        let slot = match key {
            "last" => &mut counts[0],
            "daily" => &mut counts[1],
            "weekly" => &mut counts[2],
            "monthly" => &mut counts[3],
            "yearly" => &mut counts[4],
            "check_percent" => &mut check,
            "restore_files" => &mut restore,
            _ => return Err(PolicyError::Malformed("a key of the policy")),
        };
        let most = match key {
            "check_percent" => 100,
            "restore_files" => u32::from(MAX_FILES),
            _ => MAX_KEEP,
        };
        if slot.replace(number(value, most)?).is_some() {
            return Err(PolicyError::Malformed("a key is given once"));
        }
    }
    let [last, daily, weekly, monthly, yearly] = counts;
    let keep = if counts.iter().any(Option::is_some) {
        let get = |n: Option<u32>| n.unwrap_or(0);
        Some(
            KeepPolicy::new(
                get(last),
                get(daily),
                get(weekly),
                get(monthly),
                get(yearly),
            )
            .map_err(|_| PolicyError::Malformed("the policy keeps something"))?,
        )
    } else {
        None
    };
    Ok(Policy {
        keep,
        check_percent: u8::try_from(check.unwrap_or(0)).unwrap_or(0),
        restore_files: u8::try_from(restore.unwrap_or(0)).unwrap_or(0),
    })
}
