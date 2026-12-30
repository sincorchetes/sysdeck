//! A probe behind a socket that stopped answering is asked of again, a new one (finding A-34 of
//! the audit of 2026-12-29).
//!
//! The probe reads the executable of the caller, and a file served by FUSE may never answer an
//! `open` or a `read`: the probe is then stuck, and no wait of it can end that. Given up for good,
//! as before, one such caller left every program unknown, and every call refused, until the
//! service ended. The unit of a probe takes one connection each (`Accept=yes`), so a new
//! connection is a new probe: it is asked for a few times, as many as the unit takes besides the
//! one that is stuck (`MaxConnections=4`), and then the probe is gone as it always was. A probe
//! that is a child of the service is not started again: the service may be confined by then.

use std::{
    io,
    os::fd::OwnedFd,
    path::{Path, PathBuf},
    process::Child,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

use rustix::net::{AddressFamily, SocketAddrUnix, SocketFlags, SocketType, connect, socket_with};

use super::Probe;
use crate::channel;

/// How many new probes are asked for, in the life of the service.
pub(super) const MOST_RENEWALS: usize = 3;

/// Where a probe was found, and how many more may be asked for there.
pub(super) struct Again {
    path: PathBuf,
    wait: Duration,
    left: AtomicUsize,
}

impl Again {
    pub(super) fn new(path: &Path, wait: Duration) -> Self {
        Self {
            path: path.to_owned(),
            wait,
            left: AtomicUsize::new(MOST_RENEWALS),
        }
    }
}

/// A connection to the probe behind the socket at `path`, whose answers are waited for `wait`.
pub(super) fn channel_at(path: &Path, wait: Duration) -> io::Result<OwnedFd> {
    let socket = socket_with(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )?;
    connect(&socket, &SocketAddrUnix::new(path)?)?;
    channel::bound_the_wait(&socket, wait)?;
    Ok(socket)
}

impl Probe {
    /// After the probe was given up: a new one behind the same socket, if one may still be asked
    /// for. The request that found the old one stuck is not asked again: it was refused.
    pub(super) fn renew(&self, live: &mut Option<(OwnedFd, Option<Child>)>) {
        let Some(again) = &self.again else {
            return;
        };
        let taken = again
            .left
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
                left.checked_sub(1)
            });
        if taken.is_err() {
            eprintln!("sysdeck-owners: no new probe is asked for: {MOST_RENEWALS} were");
            return;
        }
        match channel_at(&again.path, again.wait) {
            Ok(channel) => {
                eprintln!("sysdeck-owners: a new probe is asked for");
                *live = Some((channel, None));
            }
            Err(error) => eprintln!("sysdeck-owners: no new probe answered ({error})"),
        }
    }
}

#[cfg(test)]
mod tests;
