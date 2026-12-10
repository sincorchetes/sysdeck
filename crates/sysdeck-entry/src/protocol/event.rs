//! What the manager says to the greeter.

use std::io::{Read, Write};

use super::{MAX_ID, MAX_NAME, MAX_SESSIONS, MAX_TEXT, ProtocolError, valid_session_id, wire};

const HELLO: u8 = 1;
const SESSIONS: u8 = 2;
const PROMPT: u8 = 3;
const NOTICE: u8 = 4;
const READY: u8 = 5;
const REJECTED: u8 = 6;
const FAILED: u8 = 7;
const STARTED: u8 = 8;

/// A session as the greeter sees it: what to choose by and what to show. The command is the
/// manager's business and is never sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionInfo {
    pub id: String,
    pub name: String,
}

/// Why a login or the start of a session failed. A code and not a sentence: the greeter says it
/// in the language of the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// The password has expired and must be changed on a console.
    MustChangePassword = 1,
    AccountExpired = 2,
    AccountDenied = 3,
    /// The login service could not do it: the system is wrong, not the user.
    Unavailable = 4,
    /// The session asked for is not one that is offered.
    UnknownSession = 5,
}

impl Reason {
    const ALL: [Self; 5] = [
        Self::MustChangePassword,
        Self::AccountExpired,
        Self::AccountDenied,
        Self::Unavailable,
        Self::UnknownSession,
    ];

    fn from_byte(byte: u8) -> Result<Self, ProtocolError> {
        Self::ALL
            .into_iter()
            .find(|&reason| reason as u8 == byte)
            .ok_or(ProtocolError::Malformed("an unknown reason"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The first message: the version of the protocol that is spoken.
    Hello {
        version: u16,
    },
    Sessions(Vec<SessionInfo>),
    /// PAM asks something; `secret` says that what is typed must not be shown.
    Prompt {
        secret: bool,
        text: String,
    },
    /// PAM says something that asks nothing (`error` for an error message).
    Notice {
        error: bool,
        text: String,
    },
    /// The user is in: only the session to start is missing.
    Ready,
    /// A wrong password or an unknown user: the same event for both, so it does not tell which.
    Rejected,
    /// The login failed for another reason.
    Failed(Reason),
    /// The session was started.
    Started,
}

impl Event {
    /// Reads one message. `reader` must not buffer.
    pub fn read(reader: &mut impl Read) -> Result<Self, ProtocolError> {
        let len = wire::frame_len(reader)?;
        let mut body = reader.by_ref().take(len as u64);
        let event = match wire::byte(&mut body)? {
            HELLO => Self::Hello {
                version: wire::short(&mut body)?,
            },
            SESSIONS => Self::Sessions(read_sessions(&mut body)?),
            PROMPT => Self::Prompt {
                secret: wire::flag(&mut body)?,
                text: wire::text(&mut body, MAX_TEXT)?,
            },
            NOTICE => Self::Notice {
                error: wire::flag(&mut body)?,
                text: wire::text(&mut body, MAX_TEXT)?,
            },
            READY => Self::Ready,
            REJECTED => Self::Rejected,
            FAILED => Self::Failed(Reason::from_byte(wire::byte(&mut body)?)?),
            STARTED => Self::Started,
            _ => return Err(ProtocolError::Malformed("an unknown message")),
        };
        wire::finished(&body)?;
        Ok(event)
    }

    pub fn write(&self, writer: &mut impl Write) -> Result<(), ProtocolError> {
        let mut payload = Vec::new();
        match self {
            Self::Hello { version } => {
                payload.push(HELLO);
                payload.extend_from_slice(&version.to_be_bytes());
            }
            Self::Sessions(sessions) => {
                payload.push(SESSIONS);
                write_sessions(&mut payload, sessions)?;
            }
            Self::Prompt { secret, text } => {
                payload.push(PROMPT);
                wire::put_flag(&mut payload, *secret);
                wire::put_text(&mut payload, text, MAX_TEXT)?;
            }
            Self::Notice { error, text } => {
                payload.push(NOTICE);
                wire::put_flag(&mut payload, *error);
                wire::put_text(&mut payload, text, MAX_TEXT)?;
            }
            Self::Ready => payload.push(READY),
            Self::Rejected => payload.push(REJECTED),
            Self::Failed(reason) => {
                payload.push(FAILED);
                payload.push(*reason as u8);
            }
            Self::Started => payload.push(STARTED),
        }
        wire::send(writer, &payload)
    }
}

fn read_sessions(body: &mut impl Read) -> Result<Vec<SessionInfo>, ProtocolError> {
    let count = usize::from(wire::short(body)?);
    if count > MAX_SESSIONS {
        return Err(ProtocolError::Malformed("too many sessions"));
    }
    (0..count)
        .map(|_| {
            let id = wire::text(body, MAX_ID)?;
            if !valid_session_id(&id) {
                return Err(ProtocolError::Malformed("an id that cannot name a session"));
            }
            Ok(SessionInfo {
                id,
                name: wire::text(body, MAX_NAME)?,
            })
        })
        .collect()
}

fn write_sessions(out: &mut Vec<u8>, sessions: &[SessionInfo]) -> Result<(), ProtocolError> {
    if sessions.len() > MAX_SESSIONS {
        return Err(ProtocolError::Malformed("too many sessions"));
    }
    wire::put_short(out, sessions.len())?;
    for session in sessions {
        if !valid_session_id(&session.id) {
            return Err(ProtocolError::Malformed("an id that cannot name a session"));
        }
        wire::put_text(out, &session.id, MAX_ID)?;
        wire::put_text(out, &session.name, MAX_NAME)?;
    }
    Ok(())
}
