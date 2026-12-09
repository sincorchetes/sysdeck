//! The two names PAM is started with, checked before they can reach it.
//!
//! PAM reads them as C strings, so a NUL would cut the name short, and the service becomes the
//! name of a file in the folder of PAM's configuration, so a `/` would reach another one. They are
//! values that cannot be made wrong, not strings that are checked somewhere else.

use std::{error::Error, ffi::CString, fmt};

/// The longest user name, in bytes.
pub const MAX_USER: usize = 256;
/// The longest service name, in bytes.
pub const MAX_SERVICE: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidName {
    Empty,
    TooLong,
    /// A control character (NUL included), or one a service name may not have.
    NotAllowed,
}

impl fmt::Display for InvalidName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "the name is empty",
            Self::TooLong => "the name is too long",
            Self::NotAllowed => "the name has a character that is not allowed",
        })
    }
}

impl Error for InvalidName {}

/// The name of the PAM service, which is the file of its configuration: 1 to [`MAX_SERVICE`]
/// ASCII letters, digits, `.`, `_` or `-`, and not starting with a dot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service(String);

impl Service {
    pub fn new(name: &str) -> Result<Self, InvalidName> {
        check_length(name, MAX_SERVICE)?;
        let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
        if name.starts_with('.') || !name.chars().all(plain) {
            return Err(InvalidName::NotAllowed);
        }
        Ok(Self(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// For the call to PAM. It cannot fail: a name with a NUL was refused.
    pub fn to_c_string(&self) -> CString {
        c_string(&self.0)
    }
}

/// The name of the user who logs in: 1 to [`MAX_USER`] bytes with no control character. PAM and
/// its modules decide whether such a user exists; this only keeps the name whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserName(String);

impl UserName {
    pub fn new(name: &str) -> Result<Self, InvalidName> {
        check_length(name, MAX_USER)?;
        if name.chars().any(char::is_control) {
            return Err(InvalidName::NotAllowed);
        }
        Ok(Self(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// For the call to PAM. It cannot fail: a name with a NUL was refused.
    pub fn to_c_string(&self) -> CString {
        c_string(&self.0)
    }
}

fn check_length(name: &str, max: usize) -> Result<(), InvalidName> {
    match name.len() {
        0 => Err(InvalidName::Empty),
        len if len > max => Err(InvalidName::TooLong),
        _ => Ok(()),
    }
}

fn c_string(name: &str) -> CString {
    // The constructors refuse every control character, and a NUL is one.
    CString::new(name).expect("a checked name has no NUL")
}

#[cfg(test)]
mod tests;
