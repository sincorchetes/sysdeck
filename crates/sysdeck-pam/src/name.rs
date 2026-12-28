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
/// The longest name and value of an environment variable, and the longest terminal name.
pub const MAX_ENV_NAME: usize = 64;
pub const MAX_ENV_VALUE: usize = 1024;
pub const MAX_TTY: usize = 64;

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

    /// For the call to PAM. A name with a NUL was refused, so there is always one.
    pub fn to_c_string(&self) -> Option<CString> {
        c_string(&self.0)
    }
}

/// The name of the user who logs in: 1 to [`MAX_USER`] bytes with no control character, `/` or
/// `:`, and neither `.` nor `..`. Modules build paths with it (`pam_faillock`, `pam_mkhomedir`) and
/// `:` separates the fields of `passwd`. Anything else is left in (`ana@example.org`,
/// `DOMAIN\ana`): PAM and its modules decide whether such a user exists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserName(String);

impl UserName {
    pub fn new(name: &str) -> Result<Self, InvalidName> {
        check_length(name, MAX_USER)?;
        let breaks = |c: char| c.is_control() || matches!(c, '/' | ':');
        if matches!(name, "." | "..") || name.chars().any(breaks) {
            return Err(InvalidName::NotAllowed);
        }
        Ok(Self(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// For the call to PAM. A name with a NUL was refused, so there is always one.
    pub fn to_c_string(&self) -> Option<CString> {
        c_string(&self.0)
    }
}

/// The name of an environment variable the manager gives PAM: 1 to [`MAX_ENV_NAME`] ASCII letters,
/// digits or `_`, not starting with a digit. What the manager may set is its own policy; this only
/// keeps `NAME=value` from being something else (an `=` in the name would move the value).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvName(String);

impl EnvName {
    pub fn new(name: &str) -> Result<Self, InvalidName> {
        check_length(name, MAX_ENV_NAME)?;
        let starts_well = name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
        if !starts_well || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(InvalidName::NotAllowed);
        }
        Ok(Self(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The value of an environment variable the manager gives PAM: at most [`MAX_ENV_VALUE`] bytes with
/// no control character. It may be empty (`NAME=`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvValue(String);

impl EnvValue {
    pub fn new(value: &str) -> Result<Self, InvalidName> {
        if value.len() > MAX_ENV_VALUE {
            return Err(InvalidName::TooLong);
        }
        if value.chars().any(char::is_control) {
            return Err(InvalidName::NotAllowed);
        }
        Ok(Self(value.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The terminal of the login (`tty3`, `/dev/tty3`): 1 to [`MAX_TTY`] ASCII letters, digits, `/`,
/// `.`, `_` or `-`, and no `..`. `pam_systemd` and the audit read it; nothing here opens it, and
/// whoever one day does cannot be led out of `/dev`'s subfolders by it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TtyName(String);

impl TtyName {
    pub fn new(name: &str) -> Result<Self, InvalidName> {
        check_length(name, MAX_TTY)?;
        let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-');
        if name.contains("..") || !name.chars().all(plain) {
            return Err(InvalidName::NotAllowed);
        }
        Ok(Self(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// For the call to PAM. A name with a NUL was refused, so there is always one.
    pub fn to_c_string(&self) -> Option<CString> {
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

/// The constructors refuse every control character, and a NUL is one: so this is always a
/// string. It says nothing instead of panicking if it ever were not, and whoever calls PAM
/// then does not call it.
fn c_string(name: &str) -> Option<CString> {
    CString::new(name).ok()
}

#[cfg(test)]
mod tests;
