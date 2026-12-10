//! Whoever logs people in for the greeter: our manager ([`crate::entry`]) or greetd, which stays
//! until the manager has passed its tests on a real machine.

use std::io;

use sysdeck_entry::{catalog::Session, protocol::Reason};
use sysdeck_pam::Secret;

use crate::ipc::{ErrorKind, Greetd, MessageKind, Request, Response};

/// The longest text from outside that is shown, in characters.
const MAX_TEXT: usize = 256;

/// Why a login failed for another reason than a wrong answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// In the words of greetd.
    Words(String),
    /// As a code of our manager, said in the language of the screen.
    Reason(Reason),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// The user is in.
    Ready,
    /// The session was taken.
    Started,
    Ask {
        prompt: String,
        secret: bool,
    },
    /// A message that asks nothing, and is answered with nothing.
    Tell {
        text: String,
        error: bool,
    },
    /// A wrong password or an unknown user: which is not told.
    Rejected,
    Failed(Failure),
}

pub trait Backend {
    fn begin(&mut self, user: &str) -> io::Result<Reply>;
    /// `None` answers a message that asked nothing.
    fn answer(&mut self, text: Option<Secret>) -> io::Result<Reply>;
    fn start(&mut self, session: &Session) -> io::Result<Reply>;
    /// Gives up the login in progress, if there is one.
    fn cancel(&mut self);
}

impl<G: Greetd> Backend for G {
    fn begin(&mut self, user: &str) -> io::Result<Reply> {
        let response = self.call(&Request::CreateSession {
            username: user.to_owned(),
        })?;
        Ok(reply(response, Reply::Ready))
    }

    /// The protocol of greetd is JSON, so here the answer is copied and not wiped.
    fn answer(&mut self, text: Option<Secret>) -> io::Result<Reply> {
        let response = self.call(&Request::PostAuthMessageResponse {
            response: text.map(|text| String::from_utf8_lossy(text.as_bytes()).into_owned()),
        })?;
        Ok(reply(response, Reply::Ready))
    }

    fn start(&mut self, session: &Session) -> io::Result<Reply> {
        let response = self.call(&Request::StartSession {
            cmd: session.command.clone(),
            env: session.env(),
        })?;
        Ok(match response {
            Response::AuthMessage { .. } => Reply::Failed(Failure::Words(
                "greetd answered something unexpected".to_owned(),
            )),
            other => reply(other, Reply::Started),
        })
    }

    fn cancel(&mut self) {
        // greetd may have nothing to cancel; either way the screen starts over.
        let _ = self.call(&Request::CancelSession);
    }
}

/// What greetd said; `success` is what its success means where it was asked.
fn reply(response: Response, success: Reply) -> Reply {
    match response {
        Response::Success => success,
        Response::AuthMessage {
            auth_message_type: kind @ (MessageKind::Visible | MessageKind::Secret),
            auth_message,
        } => Reply::Ask {
            prompt: clean(&auth_message),
            secret: kind == MessageKind::Secret,
        },
        Response::AuthMessage {
            auth_message_type,
            auth_message,
        } => Reply::Tell {
            text: clean(&auth_message),
            error: auth_message_type == MessageKind::Error,
        },
        Response::Error {
            error_type: ErrorKind::AuthError,
            ..
        } => Reply::Rejected,
        Response::Error { description, .. } => Reply::Failed(Failure::Words(clean(&description))),
    }
}

/// Text for the screen from outside: no control characters, and short.
fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(MAX_TEXT)
        .collect()
}
