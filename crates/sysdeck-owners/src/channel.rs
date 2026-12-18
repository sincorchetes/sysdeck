//! The private channel between a service and its probe: a `socketpair` of the kind that keeps the
//! limits of each message (`SOCK_SEQPACKET`), inherited by the probe as its input. It has no name
//! on any file system. A message may carry one file descriptor (the process to tell, which the
//! kernel keeps from being mistaken for another).

use std::{
    io::{self, IoSlice, IoSliceMut},
    mem::MaybeUninit,
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    time::Duration,
};

use rustix::net::{
    AddressFamily, RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendAncillaryBuffer,
    SendAncillaryMessage, SendFlags, SocketFlags, SocketType, recvmsg, sendmsg, socketpair,
    sockopt::{Timeout, set_socket_timeout},
};

/// What one read of the channel found.
#[derive(Debug)]
pub enum Received {
    /// The other end is closed.
    Closed,
    /// A message of `len` bytes, with the descriptor it carried, if any.
    Message { len: usize, fd: Option<OwnedFd> },
    /// More than fits, or more descriptors than one: not a message of this protocol.
    Refused,
}

/// Both ends. They close when the program that runs another one starts it, so only the end that
/// is handed over (as the input of the child) is in the child.
pub fn pair() -> io::Result<(OwnedFd, OwnedFd)> {
    Ok(socketpair(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )?)
}

/// How long a read or a write of the channel may wait.
pub fn bound_the_wait(socket: impl AsFd, wait: Duration) -> io::Result<()> {
    set_socket_timeout(&socket, Timeout::Recv, Some(wait))?;
    Ok(set_socket_timeout(&socket, Timeout::Send, Some(wait))?)
}

pub fn send(socket: impl AsFd, message: &[u8], fd: Option<BorrowedFd<'_>>) -> io::Result<()> {
    let sent = match fd {
        Some(fd) => {
            let fds = [fd];
            let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
            let mut ancillary = SendAncillaryBuffer::new(&mut space);
            ancillary.push(SendAncillaryMessage::ScmRights(&fds));
            sendmsg(
                &socket,
                &[IoSlice::new(message)],
                &mut ancillary,
                SendFlags::NOSIGNAL,
            )?
        }
        None => sendmsg(
            &socket,
            &[IoSlice::new(message)],
            &mut SendAncillaryBuffer::default(),
            SendFlags::NOSIGNAL,
        )?,
    };
    if sent == message.len() {
        Ok(())
    } else {
        Err(io::ErrorKind::WriteZero.into())
    }
}

/// One message into `buffer`, which should be one byte longer than the longest message that is
/// right: a message that does not fit is refused, not cut.
pub fn receive(socket: impl AsFd, buffer: &mut [u8]) -> io::Result<Received> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut ancillary = RecvAncillaryBuffer::new(&mut space);
    let got = recvmsg(
        &socket,
        &mut [IoSliceMut::new(buffer)],
        &mut ancillary,
        RecvFlags::CMSG_CLOEXEC,
    )?;
    // Every descriptor that came is counted and all but the first are closed as they are dropped:
    // the padding of the control buffer can take two of them where one was meant.
    let mut fd = None;
    let mut count = 0_usize;
    for message in ancillary.drain() {
        if let RecvAncillaryMessage::ScmRights(fds) = message {
            for received in fds {
                count += 1;
                fd = fd.or(Some(received));
            }
        }
    }
    let too_many = count > 1;
    if got
        .flags
        .intersects(rustix::net::ReturnFlags::TRUNC | rustix::net::ReturnFlags::CTRUNC)
        || too_many
    {
        return Ok(Received::Refused);
    }
    if got.bytes == 0 {
        return Ok(Received::Closed);
    }
    Ok(Received::Message { len: got.bytes, fd })
}
