//! The socket the greeter connects to, and who is at the other end of a connection.

use std::{
    fs, io,
    os::unix::{
        fs::{FileTypeExt, PermissionsExt, chown},
        net::{UnixListener, UnixStream},
    },
    path::Path,
    time::Duration,
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    net::sockopt::socket_peercred,
};

/// Only its owner may connect.
const MODE: u32 = 0o600;

/// Listens at `path`, which only the user `owner` (the greeter) can connect to. A socket left by
/// an earlier run is replaced; anything else in its place is left alone and is an error.
///
/// The folder of `path` must be writable by this process alone: between the bind and the change
/// of owner only the one who made the socket can write to it, so connect to it.
pub fn bind(path: &Path, owner: u32) -> io::Result<UnixListener> {
    match fs::symlink_metadata(path) {
        Ok(found) if found.file_type().is_socket() => fs::remove_file(path)?,
        Ok(_) => return Err(io::Error::other("something that is not a socket is there")),
        // Not there, or not to be looked at: the bind below says which.
        Err(_) => {}
    }
    let listener = UnixListener::bind(path)?;
    // Set, and not left to the `umask`.
    fs::set_permissions(path, fs::Permissions::from_mode(MODE))?;
    chown(path, Some(owner), None)?;
    Ok(listener)
}

/// Whether a connection is waiting to be accepted, after waiting for one at most `wait`.
pub fn arrives(listener: &UnixListener, wait: Duration) -> io::Result<bool> {
    let wait = Timespec::try_from(wait).map_err(io::Error::other)?;
    let mut one = [PollFd::new(listener, PollFlags::IN)];
    Ok(poll(&mut one, Some(&wait))? > 0)
}

/// The user of the process at the other end, as the kernel says (`SO_PEERCRED`).
pub fn peer_uid(connection: &UnixStream) -> io::Result<u32> {
    Ok(socket_peercred(connection)?.uid.as_raw())
}

#[cfg(test)]
mod tests;
