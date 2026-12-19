//! One conversation with the daemon: a call is written and its reply is read before the next
//! call, so the serial of a reply is checked against the one call that is waiting. Anything that
//! is not that reply (an event, a stream, another serial, another procedure) is an error and
//! breaks the connection: there is no resynchronizing with a peer that sent it, and no retry.

use std::{
    io::{self, Read, Write},
    time::Duration,
};

use crate::{
    client_error::ClientError,
    packet::{Header, Kind, Packet, Status},
    protocol::{self, procedure},
    remote_error::RemoteError,
    xdr::{Reader, Writer},
};

mod auth;

/// A byte stream that can be given a time budget for the call that is about to start.
pub trait Channel: Read + Write {
    /// From now on, the whole call (writing it and reading the reply) has `total` to finish.
    fn begin(&mut self, total: Duration) -> io::Result<()>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    ReadWrite,
    /// The daemon refuses everything that changes something.
    ReadOnly,
}

impl Mode {
    fn flags(self) -> u32 {
        match self {
            Self::ReadWrite => 0,
            Self::ReadOnly => protocol::CONNECT_READ_ONLY,
        }
    }
}

pub struct Connection<C> {
    channel: C,
    serial: u32,
    budget: Duration,
    broken: bool,
}

impl<C: Channel> Connection<C> {
    /// A connection that is not opened yet; every call gets `budget` to finish.
    pub fn new(channel: C, budget: Duration) -> Self {
        Self {
            channel,
            serial: 0,
            budget,
            broken: false,
        }
    }

    /// Authenticates and opens `uri`. After this the connection is ready for the procedures.
    pub fn open(&mut self, uri: &str, mode: Mode) -> Result<(), ClientError> {
        self.authenticate()?;
        let mut args = Writer::new();
        args.bool(true)
            .string("uri", uri, protocol::MAX_URI_BYTES)?
            .u32(mode.flags());
        let reply = self.call(procedure::CONNECT_OPEN, &args.into_bytes())?;
        Ok(Reader::new(&reply).finish()?)
    }

    /// An earlier call left the connection unusable: it cannot be asked anything any more.
    pub fn is_broken(&self) -> bool {
        self.broken
    }

    /// Gives up the connection after `open_console`: the channel, and the serial that the
    /// packets of the stream carry. Nothing else is asked on it any more.
    pub fn into_parts(self) -> (C, u32) {
        (self.channel, self.serial)
    }

    /// Says goodbye. The daemon closes the socket after answering, and a failure here changes
    /// nothing for the caller.
    pub fn close(mut self) {
        let _ = self.call(procedure::CONNECT_CLOSE, &[]);
    }

    /// One call: the payload of the reply when the daemon answers it, `Remote` when it refuses.
    pub fn call(&mut self, procedure: i32, args: &[u8]) -> Result<Vec<u8>, ClientError> {
        self.call_within(self.budget, procedure, args)
    }

    /// The same with its own time budget: the one call that waits for a person (the polkit
    /// authentication of the connection) is given longer than the rest.
    pub(super) fn call_within(
        &mut self,
        budget: Duration,
        procedure: i32,
        args: &[u8],
    ) -> Result<Vec<u8>, ClientError> {
        if self.broken {
            return Err(ClientError::Closed);
        }
        let outcome = self.exchange(budget, procedure, args);
        if matches!(&outcome, Err(error) if !matches!(error, ClientError::Remote(_))) {
            self.broken = true;
        }
        outcome
    }

    fn exchange(
        &mut self,
        budget: Duration,
        procedure: i32,
        args: &[u8],
    ) -> Result<Vec<u8>, ClientError> {
        self.channel.begin(budget)?;
        self.serial = self.serial.wrapping_add(1);
        let header = Header {
            program: protocol::PROGRAM,
            version: protocol::VERSION,
            procedure,
            kind: Kind::Call,
            serial: self.serial,
            status: Status::Ok,
        };
        Packet::new(header, args.to_vec()).write(&mut self.channel)?;
        let reply = Packet::read(&mut self.channel)?;
        self.expect_reply_to(&reply.header, procedure)?;
        match reply.header.status {
            Status::Ok => Ok(reply.payload),
            Status::Error => Err(ClientError::Remote(RemoteError::decode(&reply.payload)?)),
            Status::Continue => Err(ClientError::Unexpected("a stream that continues")),
        }
    }

    fn expect_reply_to(&self, header: &Header, procedure: i32) -> Result<(), ClientError> {
        match header.kind {
            Kind::Reply => {}
            Kind::Event => return Err(ClientError::Unexpected("an event")),
            Kind::Call => return Err(ClientError::Unexpected("a call from the daemon")),
            Kind::Stream => return Err(ClientError::Unexpected("a stream")),
        }
        if header.program != protocol::PROGRAM || header.version != protocol::VERSION {
            return Err(ClientError::Unexpected("another program"));
        }
        if header.serial != self.serial {
            return Err(ClientError::Unexpected("a reply with another serial"));
        }
        if header.procedure != procedure {
            return Err(ClientError::Unexpected("a reply to another procedure"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
