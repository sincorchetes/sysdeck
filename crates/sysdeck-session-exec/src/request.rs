//! What the worker hands over: who, what to run, and the environment of the session.
//!
//! The user and the program come as arguments, and the environment on the input, as
//! `NAME=value` entries each ended by a NUL. It is not passed in this program's own environment
//! because this program starts as root, and a variable such as `LD_PRELOAD` in it would be
//! honored by the loader before a line of it runs. All of it is read as untrusted, bounded and
//! checked: a worker that is wrong must not become a session that is.

use std::ffi::OsString;

use crate::Error;

pub const MAX_USER: usize = 256;
pub const MAX_ARGS: usize = 64;
pub const MAX_ARG: usize = 4096;
pub const MAX_ENV_ENTRIES: usize = 256;
pub const MAX_ENV_ENTRY: usize = 4096;
pub const MAX_ENV_NAME: usize = 64;
/// The most bytes of environment read from the input: every entry at its longest, and its NUL.
pub const MAX_ENV_BYTES: usize = MAX_ENV_ENTRIES * (MAX_ENV_ENTRY + 1);

#[derive(Debug, PartialEq, Eq)]
pub struct Request {
    pub user: String,
    pub program: OsString,
    pub args: Vec<OsString>,
    /// The values are bytes: anything but a NUL may be in one.
    pub env: Vec<(String, Vec<u8>)>,
    /// What follows the environment on the input is for the program, which gets the input as its
    /// own (`--keep-input`); otherwise its input is `/dev/null`.
    pub keep_input: bool,
}

impl Request {
    /// `arguments` are those after the name of the program: the user, the program and its
    /// arguments. `environment` is what was read from the input.
    pub fn parse(
        arguments: impl IntoIterator<Item = OsString>,
        environment: &[u8],
    ) -> Result<Self, Error> {
        let mut arguments = arguments.into_iter();
        let user = arguments.next().ok_or(Error::Usage("no user"))?;
        let program = arguments.next().ok_or(Error::Usage("no program"))?;
        let args: Vec<OsString> = arguments.collect();
        if args.len() > MAX_ARGS || args.iter().any(|arg| arg.len() > MAX_ARG) {
            return Err(Error::Usage("too many arguments, or one that is too long"));
        }
        if program.is_empty() || program.len() > MAX_ARG {
            return Err(Error::Usage("the program is empty or too long"));
        }
        Ok(Self {
            user: user_name(user)?,
            program,
            args,
            env: environment_of(environment)?,
            keep_input: false,
        })
    }
}

fn user_name(user: OsString) -> Result<String, Error> {
    let user = user
        .into_string()
        .map_err(|_| Error::Usage("the user is not UTF-8"))?;
    // No user's name starts with `-`, and one that does could be taken for a flag.
    if user.is_empty()
        || user.len() > MAX_USER
        || user.starts_with('-')
        || user.chars().any(char::is_control)
    {
        return Err(Error::Usage(
            "the user is empty, too long, starts with - or has a control character",
        ));
    }
    Ok(user)
}

fn environment_of(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, Error> {
    if bytes.is_empty() {
        return Ok(vec![]);
    }
    let mut entries: Vec<&[u8]> = bytes.split(|&byte| byte == 0).collect();
    // Every entry ends with a NUL, so what follows the last one is nothing.
    if !entries.pop().is_some_and(<[u8]>::is_empty) {
        return Err(Error::Environment("the last entry does not end with a NUL"));
    }
    if entries.len() > MAX_ENV_ENTRIES {
        return Err(Error::Environment("too many entries"));
    }
    let mut env: Vec<(String, Vec<u8>)> = Vec::with_capacity(entries.len());
    for entry in entries {
        let (name, value) = split(entry)?;
        // A name given twice keeps its last value, as a shell does.
        env.retain(|(known, _)| *known != name);
        env.push((name, value));
    }
    Ok(env)
}

fn split(entry: &[u8]) -> Result<(String, Vec<u8>), Error> {
    if entry.len() > MAX_ENV_ENTRY {
        return Err(Error::Environment("an entry is too long"));
    }
    // The name is what is before the first `=`, and the value all that is after it.
    let mut parts = entry.splitn(2, |&byte| byte == b'=');
    let (Some(name), Some(value)) = (parts.next(), parts.next()) else {
        return Err(Error::Environment("an entry has no ="));
    };
    let starts_well = name
        .first()
        .is_some_and(|&c| c.is_ascii_alphabetic() || c == b'_');
    let plain = name.iter().all(|&c| c.is_ascii_alphanumeric() || c == b'_');
    if !starts_well || !plain || name.len() > MAX_ENV_NAME {
        return Err(Error::Environment("a name is not a plain identifier"));
    }
    let name = String::from_utf8(name.to_vec())
        .map_err(|_| Error::Environment("a name is not a plain identifier"))?;
    Ok((name, value.to_vec()))
}

#[cfg(test)]
mod tests;
