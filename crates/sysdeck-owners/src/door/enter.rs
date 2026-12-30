//! The service's side of the door: one handshake, with a deadline, frames of a fixed size and the
//! credentials of each frame from the kernel. Blocking: the service runs it on a thread of its own
//! for each connection, at most [`super::MOST_ENTERING`] at once (`Turns`).

use std::{
    io::{IoSlice, IoSliceMut},
    mem::MaybeUninit,
    os::{fd::OwnedFd, unix::net::UnixStream},
    time::{Duration, Instant},
};

use rustix::{
    net::{
        RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendAncillaryBuffer, SendFlags,
        recvmsg, sendmsg,
        sockopt::{Timeout, set_socket_passcred, set_socket_timeout, socket_peercred},
    },
    process::{Pid, PidfdFlags, getuid, pidfd_open},
    rand::{GetRandomFlags, getrandom},
};

use super::{CHALLENGE_LEN, HELLO_LEN, OK, READY, Role, role_of};
use crate::{Probe, looks::Look, serve::has_exited};

/// Why a connection was not let in, for the journal of the service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refused(pub &'static str);

/// What the handshake knows of the process that connected.
struct Connector {
    pid: u32,
    pidfd: OwnedFd,
}

/// Lets the connection `stream` in, or says why not, within `deadline`. `probe_for` is the probe
/// that tells the programs of a role; a role with none is not let in.
pub fn enter<'a>(
    stream: UnixStream,
    deadline: Duration,
    probe_for: impl Fn(Role) -> Option<&'a Probe>,
) -> Result<(Role, UnixStream), Refused> {
    let end = Instant::now()
        .checked_add(deadline)
        .ok_or(Refused("no time"))?;
    let connector = connector_of(&stream)?;
    set_socket_passcred(&stream, true).map_err(|_| Refused("its frames cannot be told"))?;
    send(&stream, &READY, end)?;
    let hello: [u8; HELLO_LEN] = receive(&stream, &connector, end)?;
    let role = role_of(&hello).ok_or(Refused("it said no HELLO"))?;
    let probe = probe_for(role).ok_or(Refused("nobody of that role comes in"))?;
    if look(probe, &connector)? != Look::Owner {
        return Err(Refused("it was not an owner of its role when it came"));
    }
    let mut challenge = [0u8; CHALLENGE_LEN];
    fill(&mut challenge)?;
    send(&stream, &challenge, end)?;
    let proof: [u8; CHALLENGE_LEN] = receive(&stream, &connector, end)?;
    if !same(&proof, &challenge) {
        return Err(Refused("its proof is not the challenge"));
    }
    look(probe, &connector)?;
    send(&stream, &OK, end)?;
    set_socket_timeout(&stream, Timeout::Recv, None).map_err(|_| Refused("its socket failed"))?;
    set_socket_timeout(&stream, Timeout::Send, None).map_err(|_| Refused("its socket failed"))?;
    Ok((role, stream))
}

/// The process at the other end: of this user, and held by a pidfd so that a pid that is reused
/// meanwhile is not taken for it.
fn connector_of(stream: &UnixStream) -> Result<Connector, Refused> {
    let peer = socket_peercred(stream).map_err(|_| Refused("its end cannot be told"))?;
    if peer.uid != getuid() {
        return Err(Refused("it is another user"));
    }
    let pidfd = pidfd_open(peer.pid, PidfdFlags::empty()).map_err(|_| Refused("it is gone"))?;
    let pid = u32::try_from(peer.pid.as_raw_nonzero().get()).map_err(|_| Refused("its pid"))?;
    Ok(Connector { pid, pidfd })
}

/// What the probe says of the connector, which must still be there after it was looked at.
fn look(probe: &Probe, connector: &Connector) -> Result<Look, Refused> {
    use std::os::fd::AsFd;
    let look = probe
        .look_at_the_door(connector.pid, connector.pidfd.as_fd())
        .map_err(|_| Refused("the probe did not let it in"))?;
    if has_exited(&connector.pidfd) {
        return Err(Refused("it exited while it was looked at"));
    }
    Ok(look)
}

/// How long is left until `end`, or nothing if it is past.
fn left(end: Instant) -> Result<Duration, Refused> {
    end.checked_duration_since(Instant::now())
        .filter(|left| !left.is_zero())
        .ok_or(Refused("it took too long"))
}

fn send(stream: &UnixStream, frame: &[u8], end: Instant) -> Result<(), Refused> {
    set_socket_timeout(stream, Timeout::Send, Some(left(end)?))
        .map_err(|_| Refused("its socket"))?;
    let sent = sendmsg(
        stream,
        &[IoSlice::new(frame)],
        &mut SendAncillaryBuffer::default(),
        SendFlags::NOSIGNAL,
    )
    .map_err(|_| Refused("it could not be written to"))?;
    if sent == frame.len() {
        Ok(())
    } else {
        Err(Refused("it could not be written to"))
    }
}

/// Exactly one frame of `N` bytes, written by the connector, which has not exited: a frame of
/// another size, with descriptors, with no credentials or with those of another process is not
/// one. A frame is one write of the client, which the kernel does not join with the writes of
/// another process (their credentials differ).
fn receive<const N: usize>(
    stream: &UnixStream,
    connector: &Connector,
    end: Instant,
) -> Result<[u8; N], Refused> {
    set_socket_timeout(stream, Timeout::Recv, Some(left(end)?))
        .map_err(|_| Refused("its socket"))?;
    // One byte more, so that a longer frame is seen as one.
    let mut buffer = [0u8; 64];
    let room = buffer
        .get_mut(..N.saturating_add(1))
        .ok_or(Refused("a frame"))?;
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmCredentials(1), ScmRights(1))];
    let mut ancillary = RecvAncillaryBuffer::new(&mut space);
    let got = recvmsg(
        stream,
        &mut [IoSliceMut::new(room)],
        &mut ancillary,
        RecvFlags::CMSG_CLOEXEC,
    )
    .map_err(|_| Refused("it said nothing in time"))?;
    let mut writer = None;
    let mut carried = false;
    for message in ancillary.drain() {
        match message {
            RecvAncillaryMessage::ScmCredentials(credentials) => writer = Some(credentials.pid),
            // Descriptors, or anything else: no frame carries them. What came is closed when
            // what holds it is dropped.
            _ => carried = true,
        }
    }
    // The buffer holds one byte more than the frame: a longer frame is seen by its length.
    if carried || got.bytes != N {
        return Err(Refused("it said something that is not the frame"));
    }
    if writer.map(Pid::as_raw_nonzero).map(|pid| pid.get()) != i32::try_from(connector.pid).ok() {
        return Err(Refused(
            "the frame was written by another process than the one that connected",
        ));
    }
    if has_exited(&connector.pidfd) {
        return Err(Refused("the process that connected exited"));
    }
    let mut frame = [0u8; N];
    frame.copy_from_slice(buffer.get(..N).ok_or(Refused("a frame"))?);
    Ok(frame)
}

fn fill(challenge: &mut [u8; CHALLENGE_LEN]) -> Result<(), Refused> {
    let filled = getrandom(&mut challenge[..], GetRandomFlags::empty())
        .map_err(|_| Refused("no random bytes"))?;
    if filled == CHALLENGE_LEN {
        Ok(())
    } else {
        Err(Refused("no random bytes"))
    }
}

/// The same bytes, compared in a time that does not depend on where they differ.
fn same(a: &[u8; CHALLENGE_LEN], b: &[u8; CHALLENGE_LEN]) -> bool {
    a.iter().zip(b).fold(0u8, |differ, (x, y)| differ | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_proof_is_the_same_bytes_and_nothing_else() {
        let a = [7u8; CHALLENGE_LEN];
        let mut b = a;
        assert!(same(&a, &b));
        b[CHALLENGE_LEN - 1] = 8;
        assert!(!same(&a, &b));
        b = a;
        b[0] = 0;
        assert!(!same(&a, &b));
        // Two bytes that differ in the same bits: what tells them apart must not cancel out.
        b = a;
        b[0] ^= 1;
        b[1] ^= 1;
        assert!(!same(&a, &b));
    }

    #[test]
    fn two_challenges_are_not_the_same() {
        let (mut a, mut b) = ([0u8; CHALLENGE_LEN], [0u8; CHALLENGE_LEN]);
        fill(&mut a).unwrap();
        fill(&mut b).unwrap();
        assert_ne!(a, b);
        assert_ne!(a, [0u8; CHALLENGE_LEN]);
    }
}
