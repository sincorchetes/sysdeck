use std::fmt;

use super::Invalid;
use crate::limits::MAX_URI_BYTES;

/// A URI from IPP (a device URI, a printer URI): printable ASCII without spaces, a scheme, at
/// most 4 KiB. A `user:password@` in the authority is removed when it is made, so a password
/// cannot be shown or logged.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Uri(String);

impl Uri {
    pub fn new(raw: &str) -> Result<Self, Invalid> {
        if raw.len() > MAX_URI_BYTES || !raw.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(Invalid("URI"));
        }
        let (scheme, rest) = raw.split_once(':').ok_or(Invalid("URI"))?;
        if !is_scheme(scheme) {
            return Err(Invalid("URI"));
        }
        Ok(Self(without_credentials(scheme, rest)))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn scheme(&self) -> &str {
        self.0.split_once(':').map_or("", |(scheme, _)| scheme)
    }
}

impl fmt::Display for Uri {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn is_scheme(scheme: &str) -> bool {
    let mut bytes = scheme.bytes();
    bytes.next().is_some_and(|b| b.is_ascii_alphabetic())
        && bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-'))
}

/// Drops everything up to the last `@` of the authority (what is between `//` and the first
/// `/`, `?` or `#`).
fn without_credentials(scheme: &str, rest: &str) -> String {
    let Some(after) = rest.strip_prefix("//") else {
        return format!("{scheme}:{rest}");
    };
    let end = after.find(['/', '?', '#']).unwrap_or(after.len());
    let (authority, tail) = after.split_at(end);
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    format!("{scheme}://{host}{tail}")
}
