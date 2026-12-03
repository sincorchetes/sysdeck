//! What the user types to look up: a name or an address, checked before anything is asked.
//!
//! A name is dots and labels of letters, digits, `-` and `_` (which service names use), up to
//! 253 characters and 63 in a label; a name with other letters is asked as the `xn--` form it
//! has on the wire, by whoever types it. An address is parsed by the standard library.

use std::net::IpAddr;

use crate::model::Query;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryError {
    Empty,
    /// It is neither an address nor a name that could be asked.
    Name,
}

fn is_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= 63
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// The query for what was typed.
pub fn parse(text: &str) -> Result<Query, QueryError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(QueryError::Empty);
    }
    if let Ok(address) = text.parse::<IpAddr>() {
        return Ok(Query::Address(address));
    }
    // A name may end with the dot of the root.
    let name = text.strip_suffix('.').unwrap_or(text);
    if name.len() > 253 || !name.split('.').all(is_label) {
        return Err(QueryError::Name);
    }
    Ok(Query::Name(name.to_owned()))
}

#[cfg(test)]
mod tests;
