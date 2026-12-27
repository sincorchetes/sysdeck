//! The stream of the journal that the session writes to. It is opened **after** the drop, so that
//! journald, which looks at who connects, has the lines as the user's and not as those of the
//! root process that audits the logins.

use std::{
    ffi::OsStr,
    io::{self, Write},
    net::Shutdown,
    os::{fd::OwnedFd, unix::net::UnixStream},
    path::Path,
};

/// Where journald takes the output of a program as a stream.
pub const SOCKET: &str = "/run/systemd/journal/stdout";

pub const MAX_IDENTIFIER: usize = 64;

const NO_NAME: &str = "session";

/// The name the lines of the session have in the journal: the file name of its program, with
/// nothing but letters, digits, `.`, `_` and `-`. A line break in it would be read by journald
/// as the next field of the header.
pub fn identifier(program: &OsStr) -> String {
    let name = Path::new(program)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let plain: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .take(MAX_IDENTIFIER)
        .collect();
    if plain.is_empty() {
        NO_NAME.to_owned()
    } else {
        plain
    }
}

/// What journald reads before the first line, one field on each line: the identifier, no unit,
/// the priority of a line (6, informational), no priority prefix read from the lines, and nothing
/// forwarded to syslog, the kernel log or the console.
pub fn header(identifier: &str) -> String {
    format!("{identifier}\n\n6\n0\n0\n0\n0\n")
}

/// A stream to the journal at `socket`, with its header written, that can only be written to.
pub fn open(socket: &Path, identifier: &str) -> io::Result<OwnedFd> {
    let mut stream = UnixStream::connect(socket)?;
    stream.write_all(header(identifier).as_bytes())?;
    stream.shutdown(Shutdown::Read)?;
    Ok(stream.into())
}

#[cfg(test)]
mod tests;
