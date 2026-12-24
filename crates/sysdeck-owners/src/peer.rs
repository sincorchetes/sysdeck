//! Who is at the other end of the socket of a probe that a unit of the user manager runs for one
//! service. The probe works for that program alone: anything else that connects is closed on.
//!
//! The kernel keeps the process that connected (`SO_PEERCRED` holds its `struct pid`, so its
//! number cannot be given to another process while the socket lives), and the probe opens a
//! process descriptor of it, which cannot be mistaken for another process either. That is
//! `SO_PEERPIDFD` done in two steps, since there is no `unsafe` of ours to ask for it. The user is
//! the same already (the socket is `0600` in the runtime folder of the user); what is checked is
//! that the program is the service, by the rule of the owners.
//!
//! It is a second lock, not the wall: what the probe tells (which file a process of this user
//! runs) any process of this user can read from `/proc` itself, and a process that cannot be read
//! cannot be read by the probe either. A client that connected as itself and then handed the
//! socket to another process keeps the answers, which are only that.

use std::{os::fd::AsFd, path::Path};

use rustix::{
    net::sockopt::socket_peercred,
    process::{PidfdFlags, getuid, pidfd_open},
};

use crate::{Denied, of_process, serve::has_exited};

/// Whether the process at the other end of `socket` is the program called `client`, kept by
/// `trusted` as an owner's file is, and is still there when it has been looked at.
pub fn check_client(
    socket: impl AsFd,
    proc: &Path,
    trusted: u32,
    client: &str,
) -> Result<(), Denied> {
    let peer = socket_peercred(&socket).map_err(|_| Denied::Unknown)?;
    if peer.uid != getuid() {
        return Err(Denied::Unknown);
    }
    let pid = u32::try_from(peer.pid.as_raw_nonzero().get()).map_err(|_| Denied::Unknown)?;
    let pidfd = pidfd_open(peer.pid, PidfdFlags::empty()).map_err(|_| Denied::Unknown)?;
    if has_exited(&pidfd) {
        return Err(Denied::Unknown);
    }
    let verdict = of_process(proc, pid, trusted, &[client]);
    if has_exited(&pidfd) {
        return Err(Denied::Unknown);
    }
    verdict
}

#[cfg(test)]
mod tests;
