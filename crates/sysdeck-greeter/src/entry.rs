//! The greeter's side of the protocol of `sysdeck-entryd` (see `sysdeck_entry::protocol`).
//!
//! The manager ends a connection after a few attempts, so one that is found closed when a login
//! begins is opened again.

use std::io::{self, Read, Write};

use sysdeck_entry::{
    catalog::Session,
    protocol::{Event, ProtocolError, Request, SessionInfo, VERSION, expect_version},
};
use sysdeck_pam::Secret;

use crate::backend::{Backend, Failure, Reply};

/// `S` must not buffer: a buffer would keep a copy of what is typed.
pub struct Entry<S, C> {
    connect: C,
    /// `None` after a failure, until the next login.
    link: Option<S>,
    sessions: Vec<SessionInfo>,
}

impl<S, C> Entry<S, C>
where
    S: Read + Write,
    C: FnMut() -> io::Result<S>,
{
    /// Connects and learns which sessions there are: the manager says, not the greeter.
    pub fn new(connect: C) -> io::Result<Self> {
        let mut entry = Self {
            connect,
            link: None,
            sessions: vec![],
        };
        entry.open()?;
        Ok(entry)
    }

    /// The sessions offered, as the screen takes them: only their id and name are known here.
    pub fn sessions(&self) -> Vec<Session> {
        self.sessions
            .iter()
            .map(|info| Session {
                id: info.id.clone(),
                name: info.name.clone(),
                command: vec![],
                desktops: vec![],
            })
            .collect()
    }

    fn open(&mut self) -> io::Result<()> {
        self.link = Some((self.connect)()?);
        self.send(&Request::Hello { version: VERSION })?;
        let Event::Hello { version } = self.receive()? else {
            return Err(unexpected());
        };
        expect_version(version).map_err(io::Error::other)?;
        self.send(&Request::ListSessions)?;
        let Event::Sessions(sessions) = self.receive()? else {
            return Err(unexpected());
        };
        self.sessions = sessions;
        Ok(())
    }

    fn send(&mut self, request: &Request) -> io::Result<()> {
        self.with_link(|link| request.write(link))
    }

    fn receive(&mut self) -> io::Result<Event> {
        self.with_link(|link| Event::read(link))
    }

    /// A link that failed once is not used again.
    fn with_link<T>(
        &mut self,
        act: impl FnOnce(&mut S) -> Result<T, ProtocolError>,
    ) -> io::Result<T> {
        let link = self.link.as_mut().ok_or(io::ErrorKind::NotConnected)?;
        act(link).map_err(|error| {
            self.link = None;
            io::Error::other(error)
        })
    }

    fn exchange(&mut self, request: &Request) -> io::Result<Reply> {
        self.send(request)?;
        Ok(match self.receive()? {
            Event::Ready => Reply::Ready,
            Event::Started => Reply::Started,
            Event::Prompt { secret, text } => Reply::Ask {
                prompt: text,
                secret,
            },
            Event::Notice { error, text } => Reply::Tell { text, error },
            Event::Rejected => Reply::Rejected,
            Event::Failed(reason) => Reply::Failed(Failure::Reason(reason)),
            Event::Hello { .. } | Event::Sessions(_) => return Err(unexpected()),
        })
    }
}

impl<S, C> Backend for Entry<S, C>
where
    S: Read + Write,
    C: FnMut() -> io::Result<S>,
{
    fn begin(&mut self, user: &str) -> io::Result<Reply> {
        let request = Request::Begin {
            user: user.to_owned(),
        };
        match self.exchange(&request) {
            Ok(reply) => Ok(reply),
            // Nothing secret is in it, so it can be sent again.
            Err(_) => {
                self.open()?;
                self.exchange(&request)
            }
        }
    }

    fn answer(&mut self, text: Option<&str>) -> io::Result<Reply> {
        let secret = match text.map(|text| Secret::from_bytes(text.as_bytes())) {
            None => None,
            Some(Ok(secret)) => Some(secret),
            // Longer than PAM takes: refused, never cut into another password.
            Some(Err(_)) => return Ok(Reply::Rejected),
        };
        self.exchange(&Request::Answer(secret))
    }

    fn start(&mut self, session: &Session) -> io::Result<Reply> {
        self.exchange(&Request::Start {
            session: session.id.clone(),
        })
    }

    fn cancel(&mut self) {
        // A manager that already hung up has nothing to cancel.
        let _ = self.send(&Request::Cancel);
    }
}

fn unexpected() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "the login manager answered something unexpected",
    )
}

#[cfg(test)]
mod tests;
