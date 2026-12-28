//! What the three texts of this crate (the profile, the journal, the record) have in common: a
//! bound before anything is read, plain ASCII, and a failure that says where and never echoes the text.

use std::fmt;

use sysdeck_libvirt::DomainUuid;

/// Why a text is not one of ours. The files are root's or the unit's own, but they are read as
/// untrusted all the same: a text that does not fit is refused whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodecError {
    TooLarge,
    TooManyLines,
    /// The first line that is wrong (counted from 1), and what is wrong with it.
    Line {
        number: usize,
        what: &'static str,
    },
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => f.write_str("the text is larger than it can be"),
            Self::TooManyLines => f.write_str("the text has more lines than it can have"),
            Self::Line { number, what } => write!(f, "line {number}: {what}"),
        }
    }
}

impl std::error::Error for CodecError {}

pub(crate) fn wrong(number: usize, what: &'static str) -> CodecError {
    CodecError::Line { number, what }
}

/// Before a line is read: not over `max` bytes, ASCII, and no control character but the line feed
/// (so no carriage return either: a text that came through another system is not ours).
pub(crate) fn plain(text: &str, max: usize) -> Result<(), CodecError> {
    if text.len() > max {
        return Err(CodecError::TooLarge);
    }
    let bad = text
        .bytes()
        .position(|byte| !(byte == b'\n' || (0x20..0x7f).contains(&byte)));
    match bad {
        Some(at) => Err(wrong(
            text.as_bytes().get(..at).map_or(1, |before| {
                let breaks = before.iter().filter(|b| **b == b'\n').count();
                breaks.saturating_add(1)
            }),
            "only plain ASCII",
        )),
        None => Ok(()),
    }
}

/// `8-4-4-4-12` digits **in lower case**, as the machine itself writes it.
pub(crate) fn uuid(word: &str) -> Option<DomainUuid> {
    let uuid = DomainUuid::parse(word).ok()?;
    (uuid.to_string() == word).then_some(uuid)
}

/// Unix seconds as plain digits: no sign, no leading zero, 20 digits at most.
pub(crate) fn seconds(word: &str) -> Option<u64> {
    let plain = !word.is_empty()
        && word.len() <= 20
        && word.bytes().all(|byte| byte.is_ascii_digit())
        && (word == "0" || !word.starts_with('0'));
    plain.then(|| word.parse().ok()).flatten()
}
