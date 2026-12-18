//! The TXT record of a DNS-SD service and the names it announces. Anyone on the network can send
//! them, so a record is read only up to a bound, only a few keys are kept, and a host or a resource
//! that does not pass the rules of the connection selector (`docs/design/printing.md`) is dropped
//! instead of being cleaned up.

use std::net::IpAddr;

use sysdeck_ipp::SafeText;

use super::model::TEXT_WIDTH;

/// Strings of a TXT record that are looked at.
const MOST_RECORDS: usize = 64;
/// Longest string of a TXT record (RFC 6763 allows 255 bytes, one length byte).
const MOST_RECORD_BYTES: usize = 255;
const MOST_RESOURCE: usize = 127;
const MOST_HOST: usize = 253;
const MOST_LABEL: usize = 63;
const UUID_LENGTH: usize = 36;

/// The keys of the TXT record that the panel uses.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Txt {
    pub resource: Option<String>,
    pub model: SafeText,
    pub note: SafeText,
    pub uuid: Option<String>,
    pub formats: SafeText,
    pub urf: SafeText,
    pub color: Option<bool>,
    pub duplex: Option<bool>,
}

/// Reads `key=value` strings; the first of a key wins, keys are case-insensitive, strings that
/// are too long and keys that are not used are skipped.
pub fn parse(records: &[Vec<u8>]) -> Txt {
    let mut txt = Txt::default();
    let mut seen: Vec<String> = Vec::new();
    for record in records.iter().take(MOST_RECORDS) {
        if record.len() > MOST_RECORD_BYTES {
            continue;
        }
        let record = String::from_utf8_lossy(record);
        let (key, value) = record.split_once('=').unwrap_or((&record, ""));
        let key = key.to_ascii_lowercase();
        if seen.contains(&key) {
            continue;
        }
        seen.push(key.clone());
        let text = || SafeText::new(value, TEXT_WIDTH);
        match key.as_str() {
            "rp" => txt.resource = resource(value),
            "ty" => txt.model = text(),
            "note" => txt.note = text(),
            "uuid" => txt.uuid = uuid(value),
            "pdl" => txt.formats = text(),
            "urf" => txt.urf = text(),
            "color" => txt.color = flag(value),
            "duplex" => txt.duplex = flag(value),
            _ => {}
        }
    }
    txt
}

fn flag(value: &str) -> Option<bool> {
    match value.to_ascii_uppercase().as_str() {
        "T" => Some(true),
        "F" => Some(false),
        _ => None,
    }
}

/// `[A-Za-z0-9_./-]`, at most 127 characters, no `..`; the first slash is dropped.
pub fn resource(value: &str) -> Option<String> {
    let value = value.strip_prefix('/').unwrap_or(value);
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '/' | '-');
    (!value.is_empty()
        && value.len() <= MOST_RESOURCE
        && !value.starts_with('/')
        && !value.contains("..")
        && value.chars().all(allowed))
    .then(|| value.to_owned())
}

/// Hexadecimal digits and hyphens, the length of a UUID.
fn uuid(value: &str) -> Option<String> {
    (value.len() == UUID_LENGTH && value.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
        .then(|| value.to_ascii_lowercase())
}

/// A DNS name: labels of `[A-Za-z0-9-]` of 1 to 63 characters that neither start nor end with a
/// hyphen, 253 in all. One final dot is accepted and removed.
pub fn host(value: &str) -> Option<String> {
    let name = value.strip_suffix('.').unwrap_or(value);
    let label = |label: &str| {
        (1..=MOST_LABEL).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    (!name.is_empty() && name.len() <= MOST_HOST && name.split('.').all(label))
        .then(|| name.to_owned())
}

/// The text of an address, only if it is one.
pub fn address(value: &str) -> Option<IpAddr> {
    value.parse().ok()
}

#[cfg(test)]
mod tests;
