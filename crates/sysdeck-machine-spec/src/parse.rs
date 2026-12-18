//! From bytes to a `Profile`: the TOML parser is hostile-input code, so everything that can be
//! decided before and right after it is decided there.

use crate::error::SpecError;
use crate::hostdev::HostDevice;
use crate::limits::{MAX_DEPTH, MAX_MESSAGE, MAX_PROFILE_BYTES};
use crate::schema::{Profile, SCHEMA_VERSION};
use crate::text::is_hidden;
use std::io::Read;
use toml::{Table, Value};

/// Reads at most `MAX_PROFILE_BYTES` and refuses a longer input without reading the rest.
pub fn read_bounded(reader: impl Read) -> Result<Vec<u8>, SpecError> {
    let mut bytes = Vec::new();
    let limit = u64::try_from(MAX_PROFILE_BYTES)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    reader
        .take(limit)
        .read_to_end(&mut bytes)
        .map_err(|_| SpecError::Toml("the profile could not be read".to_owned()))?;
    if bytes.len() > MAX_PROFILE_BYTES {
        return Err(SpecError::TooLarge {
            max: MAX_PROFILE_BYTES,
        });
    }
    Ok(bytes)
}

/// The text of the file: bounded, UTF-8, with no control character but tab and line breaks.
pub fn bounded_text(bytes: &[u8]) -> Result<&str, SpecError> {
    if bytes.len() > MAX_PROFILE_BYTES {
        return Err(SpecError::TooLarge {
            max: MAX_PROFILE_BYTES,
        });
    }
    let text = std::str::from_utf8(bytes).map_err(|_| SpecError::NotUtf8)?;
    if text
        .chars()
        .any(|c| is_hidden(c) && !matches!(c, '\t' | '\n' | '\r'))
    {
        return Err(SpecError::ControlCharacter);
    }
    Ok(text)
}

/// A message of the parser, safe to show: it may quote the hostile text, so it is cleaned and cut.
fn tame(message: &str) -> String {
    message
        .chars()
        .take(MAX_MESSAGE)
        .map(|c| if is_hidden(c) { '?' } else { c })
        .collect()
}

fn walk(value: &Value, depth: usize) -> Result<(), SpecError> {
    let too_deep = || SpecError::TooDeep { max: MAX_DEPTH };
    match value {
        Value::Datetime(_) => Err(SpecError::DateTime),
        _ if depth > MAX_DEPTH && matches!(value, Value::Array(_) | Value::Table(_)) => {
            Err(too_deep())
        }
        Value::Array(items) => items.iter().try_for_each(|item| walk(item, depth + 1)),
        Value::Table(table) => table.values().try_for_each(|item| walk(item, depth + 1)),
        _ => Ok(()),
    }
}

/// Parses a profile file. The result is not yet cross-checked (`check`).
pub fn parse(bytes: &[u8]) -> Result<Profile<HostDevice>, SpecError> {
    let table: Table = bounded_text(bytes)?
        .parse()
        .map_err(|e: toml::de::Error| SpecError::Toml(tame(e.message())))?;
    table.values().try_for_each(|value| walk(value, 2))?;
    match table.get("schema") {
        Some(Value::Integer(version)) if *version == i64::from(SCHEMA_VERSION) => {}
        _ => return Err(SpecError::Schema),
    }
    table
        .try_into()
        .map_err(|e: toml::de::Error| SpecError::Toml(tame(e.message())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_bound_is_exact() {
        let at = vec![b'#'; MAX_PROFILE_BYTES];
        let over = vec![b'#'; MAX_PROFILE_BYTES + 1];
        assert!(bounded_text(&at).is_ok());
        assert!(matches!(
            bounded_text(&over),
            Err(SpecError::TooLarge { .. })
        ));
        assert_eq!(read_bounded(&at[..]).unwrap().len(), MAX_PROFILE_BYTES);
        assert!(matches!(
            read_bounded(&over[..]),
            Err(SpecError::TooLarge { .. })
        ));
    }

    #[test]
    fn a_reader_is_not_read_past_the_bound() {
        let endless = std::io::repeat(b'a');
        assert!(matches!(
            read_bounded(endless),
            Err(SpecError::TooLarge { .. })
        ));
    }

    #[test]
    fn text_must_be_utf8_without_controls() {
        assert_eq!(bounded_text(&[0xff, 0xfe]), Err(SpecError::NotUtf8));
        for bad in ["a\0b", "a\x1b[2J", "a\u{202E}b", "a\x7f"] {
            assert_eq!(
                bounded_text(bad.as_bytes()),
                Err(SpecError::ControlCharacter),
                "{bad:?}"
            );
        }
        assert!(bounded_text(b"a\tb\r\nc").is_ok());
    }

    #[test]
    fn parser_messages_are_cleaned_and_cut() {
        let hostile = format!("{}\u{202E}\x1b[2J", "x".repeat(500));
        let tamed = tame(&hostile);
        assert_eq!(tamed.chars().count(), MAX_MESSAGE);
        assert_eq!(tame("a\u{202E}b\x1bc"), "a?b?c");
    }

    #[test]
    fn depth_and_date_times_are_walked() {
        let parse_value = |text: &str| text.parse::<Table>().unwrap();
        let nested = |n: usize| format!("a = {}1{}", "[".repeat(n), "]".repeat(n));
        assert!(walk(&Value::Table(parse_value(&nested(MAX_DEPTH - 1))), 1).is_ok());
        assert!(walk(&Value::Table(parse_value(&nested(MAX_DEPTH))), 1).is_err());
        assert_eq!(
            walk(&Value::Table(parse_value("a = 1979-05-27")), 1),
            Err(SpecError::DateTime)
        );
        assert_eq!(
            walk(&Value::Table(parse_value("a = [{ b = 07:32:00 }]")), 1),
            Err(SpecError::DateTime)
        );
    }
}
