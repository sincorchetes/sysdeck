//! The steps of a login, as greetd lets them happen: a user name, then whatever PAM asks (a
//! password, a code), then the session to start. This holds no screen and no words of its own:
//! the screen shows [`Login::step`] and the [`Note`]s in its own language.
//!
//! What greetd or PAM say is shown to the user, so it goes through [`clean`]: an escape sequence
//! is not text.

use std::io;

use sysdeck_entry::catalog::Session;

use crate::ipc::{ErrorKind, Greetd, MessageKind, Request, Response};

/// The longest user name and the longest answer taken, in characters.
const MAX_USER: usize = 256;
const MAX_ANSWER: usize = 1024;
/// The most messages PAM may send before it asks or ends: a greetd that never stops is cut off.
const MAX_MESSAGES: usize = 16;
const MAX_TEXT: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Waiting for a user name.
    User,
    /// PAM asks something; `secret` says that what is typed must not be shown.
    Asking { prompt: String, secret: bool },
    /// The user is in: only the session to start is missing.
    Ready,
    /// greetd took the session; the greeter has nothing left to do.
    Started,
}

/// What the user should be told, apart from what is asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    /// A message of PAM, in the language of PAM.
    Pam { text: String, error: bool },
    /// The name is empty, too long or has control characters.
    BadUser,
    /// A wrong password or an unknown user: greetd does not tell which.
    Rejected,
    /// greetd refused for another reason, in its own words.
    Failed(String),
}

pub struct Login<G: Greetd> {
    greetd: G,
    step: Step,
    notes: Vec<Note>,
}

impl<G: Greetd> Login<G> {
    pub fn new(greetd: G) -> Self {
        Self {
            greetd,
            step: Step::User,
            notes: vec![],
        }
    }

    pub fn step(&self) -> &Step {
        &self.step
    }

    /// What there is to tell since the last name was sent.
    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    /// Starts a login for `user`.
    pub fn begin(&mut self, user: &str) -> io::Result<()> {
        self.notes.clear();
        if user.is_empty() || user.chars().count() > MAX_USER || user.chars().any(char::is_control)
        {
            self.notes.push(Note::BadUser);
            return Ok(());
        }
        let response = self.greetd.call(&Request::CreateSession {
            username: user.to_owned(),
        })?;
        self.advance(response)
    }

    /// The answer to what PAM asked. Anywhere else it does nothing.
    pub fn answer(&mut self, text: &str) -> io::Result<()> {
        if !matches!(self.step, Step::Asking { .. }) {
            return Ok(());
        }
        self.notes.clear();
        let response = self.greetd.call(&Request::PostAuthMessageResponse {
            response: Some(text.chars().take(MAX_ANSWER).collect()),
        })?;
        self.advance(response)
    }

    /// Starts `session` for the user who is in. Anywhere else it does nothing.
    pub fn start(&mut self, session: &Session) -> io::Result<()> {
        if self.step != Step::Ready {
            return Ok(());
        }
        let response = self.greetd.call(&Request::StartSession {
            cmd: session.command.clone(),
            env: session.env(),
        })?;
        match response {
            Response::Success => self.step = Step::Started,
            other => self.refused(other),
        }
        Ok(())
    }

    /// Gives up the login in progress, and goes back to asking for a name.
    pub fn cancel(&mut self) {
        if self.step != Step::Started {
            // greetd may have nothing to cancel; either way the screen starts over.
            let _ = self.greetd.call(&Request::CancelSession);
            self.step = Step::User;
        }
    }

    /// Takes what greetd answered, answering again to the messages that ask nothing.
    fn advance(&mut self, mut response: Response) -> io::Result<()> {
        for _ in 0..MAX_MESSAGES {
            match response {
                Response::Success => {
                    self.step = Step::Ready;
                    return Ok(());
                }
                Response::AuthMessage {
                    auth_message_type: kind @ (MessageKind::Visible | MessageKind::Secret),
                    auth_message,
                } => {
                    self.step = Step::Asking {
                        prompt: clean(&auth_message),
                        secret: kind == MessageKind::Secret,
                    };
                    return Ok(());
                }
                Response::AuthMessage {
                    auth_message_type,
                    auth_message,
                } => {
                    self.notes.push(Note::Pam {
                        text: clean(&auth_message),
                        error: auth_message_type == MessageKind::Error,
                    });
                    response = self
                        .greetd
                        .call(&Request::PostAuthMessageResponse { response: None })?;
                }
                refused @ Response::Error { .. } => {
                    self.refused(refused);
                    return Ok(());
                }
            }
        }
        self.notes
            .push(Note::Failed("too many messages from PAM".to_owned()));
        self.cancel();
        Ok(())
    }

    /// An answer that is a refusal: it is told, and the login starts over.
    fn refused(&mut self, response: Response) {
        let note = match response {
            Response::Error {
                error_type: ErrorKind::AuthError,
                ..
            } => Note::Rejected,
            Response::Error { description, .. } => Note::Failed(clean(&description)),
            _ => Note::Failed("greetd answered something unexpected".to_owned()),
        };
        self.notes.push(note);
        self.cancel();
    }
}

/// Text for the screen from outside: no control characters, and short.
fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(MAX_TEXT)
        .collect()
}

#[cfg(test)]
mod tests;
