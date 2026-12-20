//! One line of the protocol: `verb key=value key=value`. Strict on purpose: a single space between
//! tokens, the keys in the order the verb has them, each present once, nothing else, and every
//! value checked against the type it becomes. What decodes is exactly what encodes, so a line has
//! one reading and the privileged side never acts on something the other side did not mean.

use std::path::PathBuf;
use std::vec::IntoIter;

use sysdeck_backup_snap::{LvUuid, LvmName, SnapshotName, Tenths};

use crate::error::WireError;

/// A request or a line of a reply is never longer than this.
pub const MAX_LINE: usize = 1024;
const MAX_PATH: usize = 255;
const MAX_DIGITS: usize = 20;

pub struct Line<'a> {
    pub verb: &'a str,
    pairs: IntoIter<(&'a str, &'a str)>,
}

fn word(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 16
        && text.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

impl<'a> Line<'a> {
    /// `text` has no end of line.
    pub fn parse(text: &'a str) -> Result<Self, WireError> {
        Self::parse_with(text, MAX_LINE)
    }

    /// The same, for a line that may be as long as `most` bytes: the rows of a list.
    pub fn parse_with(text: &'a str, most: usize) -> Result<Self, WireError> {
        if text.len() > most {
            return Err(WireError::TooLong);
        }
        let mut tokens = text.split(' ');
        let verb = tokens
            .next()
            .filter(|verb| {
                word(verb) || ["OK", "SEEN", "SNAP", "ENT", "PROGRESS", "MNT"].contains(verb)
            })
            .ok_or(WireError::Malformed("a line starts with a verb"))?;
        let mut pairs = Vec::new();
        for token in tokens {
            let (key, value) = token
                .split_once('=')
                .filter(|(key, value)| word(key) && !value.is_empty() && !value.contains('='))
                .ok_or(WireError::Malformed("a field is key=value"))?;
            pairs.push((key, value));
        }
        Ok(Self {
            verb,
            pairs: pairs.into_iter(),
        })
    }

    /// The key of the next field, without taking it.
    pub fn next_key(&self) -> Option<&'a str> {
        self.pairs.clone().next().map(|(key, _)| key)
    }

    /// The next field must be `key`.
    pub fn take(&mut self, key: &str) -> Result<&'a str, WireError> {
        match self.pairs.next() {
            Some((found, value)) if found == key => Ok(value),
            _ => Err(WireError::Malformed(
                "a field is missing, repeated or out of order",
            )),
        }
    }

    pub fn end(mut self) -> Result<(), WireError> {
        match self.pairs.next() {
            None => Ok(()),
            Some(_) => Err(WireError::Malformed("a field that the verb does not have")),
        }
    }
}

pub fn name(value: &str) -> Result<LvmName, WireError> {
    LvmName::new(value).map_err(|_| WireError::Malformed("a volume name"))
}

pub fn uuid(value: &str) -> Result<LvUuid, WireError> {
    LvUuid::new(value).map_err(|_| WireError::Malformed("an LV uuid"))
}

pub fn snapshot(value: &str) -> Result<SnapshotName, WireError> {
    SnapshotName::parse(value).map_err(|_| WireError::Malformed("a snapshot name"))
}

/// Digits only, no sign, no leading zero: one way to write each number.
pub fn number(value: &str) -> Result<u64, WireError> {
    let bad = WireError::Malformed("a number");
    let plain = !value.is_empty()
        && value.len() <= MAX_DIGITS
        && value.bytes().all(|b| b.is_ascii_digit())
        && (value == "0" || !value.starts_with('0'));
    if plain {
        value.parse().map_err(|_| bad)
    } else {
        Err(bad)
    }
}

pub fn flag(value: &str) -> Result<bool, WireError> {
    match value {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(WireError::Malformed("a flag is 0 or 1")),
    }
}

pub fn tenths(value: &str) -> Result<Tenths, WireError> {
    let bad = WireError::Malformed("a level from 0 to 1000");
    u16::try_from(number(value)?)
        .ok()
        .and_then(Tenths::new)
        .ok_or(bad)
}

/// A path that needs no quoting and goes nowhere surprising: absolute, plain characters, no empty
/// part, no `.` or `..`.
pub fn plain_path(value: &str) -> Result<PathBuf, WireError> {
    let bad = WireError::Malformed("a plain absolute path");
    let chars = value
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"/_.+-".contains(&b));
    let parts = value.strip_prefix('/').is_some_and(|rest| {
        rest.split('/')
            .all(|p| !p.is_empty() && p != "." && p != "..")
    });
    if value.len() <= MAX_PATH && chars && parts {
        Ok(PathBuf::from(value))
    } else {
        Err(bad)
    }
}

/// For the other direction: a path as text if it is a plain one.
pub fn plain_text(path: &std::path::Path) -> Option<&str> {
    path.to_str().filter(|text| plain_path(text).is_ok())
}
