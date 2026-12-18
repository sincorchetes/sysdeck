//! Newtypes so that an unchecked string cannot reach a request: a name, a job id, a MIME type
//! and a URI are validated once, when they are made.

use std::fmt;

use crate::error::Error;

mod uri;

pub use uri::Uri;

/// Why an argument was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Invalid(pub &'static str);

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid {}", self.0)
    }
}

impl std::error::Error for Invalid {}

impl From<Invalid> for Error {
    fn from(invalid: Invalid) -> Self {
        Self::Invalid(invalid.0)
    }
}

const MAX_PRINTER_NAME: usize = 127;
const MAX_MIME_TYPE: usize = 127;

/// A printer or class name: `[A-Za-z0-9_.-]{1,127}`. It can go into a URI or a D-Bus call.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PrinterName(String);

impl PrinterName {
    pub fn new(name: &str) -> Result<Self, Invalid> {
        let allowed = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-');
        if name.is_empty() || name.len() > MAX_PRINTER_NAME || !name.bytes().all(allowed) {
            return Err(Invalid("printer name"));
        }
        Ok(Self(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PrinterName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A job id: a positive `i32`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct JobId(i32);

impl JobId {
    pub fn new(id: i32) -> Result<Self, Invalid> {
        if id > 0 {
            Ok(Self(id))
        } else {
            Err(Invalid("job id"))
        }
    }

    pub fn get(self) -> i32 {
        self.0
    }
}

impl fmt::Display for JobId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// A MIME media type such as `application/pdf`: lowercase `type/subtype`, at most 127 bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MimeType(String);

impl MimeType {
    pub fn new(mime: &str) -> Result<Self, Invalid> {
        let token = |part: &str| {
            !part.is_empty()
                && part.bytes().all(|b| {
                    b.is_ascii_lowercase()
                        || b.is_ascii_digit()
                        || matches!(b, b'.' | b'+' | b'-' | b'_')
                })
        };
        match mime.split_once('/') {
            Some((kind, sub)) if mime.len() <= MAX_MIME_TYPE && token(kind) && token(sub) => {
                Ok(Self(mime.to_owned()))
            }
            _ => Err(Invalid("MIME type")),
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests;
