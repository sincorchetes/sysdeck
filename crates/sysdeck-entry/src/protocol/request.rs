//! What the greeter says to the manager.

use std::io::{Read, Write};

use sysdeck_pam::Secret;

use super::{MAX_ID, MAX_USER, ProtocolError, valid_session_id, wire};

const HELLO: u8 = 1;
const LIST_SESSIONS: u8 = 2;
const BEGIN: u8 = 3;
const ANSWER: u8 = 4;
const START: u8 = 5;
const CANCEL: u8 = 6;

/// There is no `PartialEq`: a [`Secret`] cannot be compared by accident.
#[derive(Debug)]
pub enum Request {
    /// The first message: the version of the protocol that is spoken.
    Hello {
        version: u16,
    },
    ListSessions,
    /// Starts a login for a user.
    Begin {
        user: String,
    },
    /// The answer to a prompt, or `None` to a message that asked nothing.
    Answer(Option<Secret>),
    /// Starts the session with this id, for the user who is in. Never a command.
    Start {
        session: String,
    },
    /// Gives up the login in progress.
    Cancel,
}

impl Request {
    /// Reads one message. `reader` must not buffer (see the module above).
    pub fn read(reader: &mut impl Read) -> Result<Self, ProtocolError> {
        let len = wire::frame_len(reader)?;
        let mut body = reader.by_ref().take(len as u64);
        let request = match wire::byte(&mut body)? {
            HELLO => Self::Hello {
                version: wire::short(&mut body)?,
            },
            LIST_SESSIONS => Self::ListSessions,
            BEGIN => Self::Begin {
                user: user_name(wire::text(&mut body, MAX_USER)?)?,
            },
            ANSWER => Self::Answer(if wire::flag(&mut body)? {
                Some(wire::secret(&mut body)?)
            } else {
                None
            }),
            START => Self::Start {
                session: session_id(wire::text(&mut body, MAX_ID)?)?,
            },
            CANCEL => Self::Cancel,
            _ => return Err(ProtocolError::Malformed("an unknown message")),
        };
        wire::finished(&body)?;
        Ok(request)
    }

    /// Writes one message. `writer` must not buffer.
    pub fn write(&self, writer: &mut impl Write) -> Result<(), ProtocolError> {
        let mut payload = Vec::new();
        match self {
            Self::Hello { version } => {
                payload.push(HELLO);
                payload.extend_from_slice(&version.to_be_bytes());
            }
            Self::ListSessions => payload.push(LIST_SESSIONS),
            Self::Begin { user } => {
                payload.push(BEGIN);
                wire::put_text(&mut payload, &user_name(user.clone())?, MAX_USER)?;
            }
            Self::Answer(Some(secret)) => return write_answer(writer, secret),
            Self::Answer(None) => {
                payload.push(ANSWER);
                wire::put_flag(&mut payload, false);
            }
            Self::Start { session } => {
                payload.push(START);
                wire::put_text(&mut payload, &session_id(session.clone())?, MAX_ID)?;
            }
            Self::Cancel => payload.push(CANCEL),
        }
        wire::send(writer, &payload)
    }
}

fn user_name(user: String) -> Result<String, ProtocolError> {
    if user.is_empty() {
        Err(ProtocolError::Malformed("an empty user name"))
    } else {
        Ok(user)
    }
}

fn session_id(id: String) -> Result<String, ProtocolError> {
    if valid_session_id(&id) {
        Ok(id)
    } else {
        Err(ProtocolError::Malformed("an id that cannot name a session"))
    }
}

/// An answer is written from the secret itself, in two writes, and never copied into a buffer
/// that is not wiped.
fn write_answer(writer: &mut impl Write, secret: &Secret) -> Result<(), ProtocolError> {
    let mut head = Vec::with_capacity(8);
    head.extend_from_slice(&wire::frame_header(secret.len().saturating_add(1 + 1 + 2))?);
    head.push(ANSWER);
    wire::put_flag(&mut head, true);
    wire::put_short(&mut head, secret.len())?;
    writer.write_all(&head)?;
    writer.write_all(secret.as_bytes())?;
    writer.flush()?;
    Ok(())
}
