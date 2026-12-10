//! The steps of a login: a user name, then whatever PAM asks (a password, a code), then the
//! session to start. This holds no screen and no words of its own: the screen shows
//! [`Login::step`] and the [`Note`]s in its own language. Who logs in is a [`Backend`].

use std::io;

use sysdeck_entry::catalog::Session;
use sysdeck_pam::Secret;

use crate::backend::{Backend, Failure, Reply};

/// The longest user name taken, in characters.
const MAX_USER: usize = 256;
/// The most messages PAM may send before it asks or ends: one that never stops is cut off.
const MAX_MESSAGES: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Waiting for a user name.
    User,
    /// PAM asks something; `secret` says that what is typed must not be shown.
    Asking { prompt: String, secret: bool },
    /// The user is in: only the session to start is missing.
    Ready,
    /// The session was taken; the greeter has nothing left to do.
    Started,
}

/// What the user should be told, apart from what is asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    /// A message of PAM, in the language of PAM.
    Pam { text: String, error: bool },
    /// The name is empty, too long or has control characters.
    BadUser,
    /// A wrong password or an unknown user: which is not told.
    Rejected,
    /// Refused for another reason.
    Failed(Failure),
}

pub struct Login<B: Backend> {
    backend: B,
    step: Step,
    notes: Vec<Note>,
}

impl<B: Backend> Login<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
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
        let reply = self.backend.begin(user)?;
        self.advance(reply)
    }

    /// The answer to what PAM asked. Anywhere else it does nothing.
    pub fn answer(&mut self, text: Secret) -> io::Result<()> {
        if !matches!(self.step, Step::Asking { .. }) {
            return Ok(());
        }
        self.notes.clear();
        let reply = self.backend.answer(Some(text))?;
        self.advance(reply)
    }

    /// An answer that cannot be sent as it was typed: told as a wrong one, and the login starts
    /// over.
    pub fn refuse(&mut self) {
        self.notes = vec![Note::Rejected];
        self.cancel();
    }

    /// Starts `session` for the user who is in. Anywhere else it does nothing.
    pub fn start(&mut self, session: &Session) -> io::Result<()> {
        if self.step != Step::Ready {
            return Ok(());
        }
        let reply = self.backend.start(session)?;
        self.advance(reply)
    }

    /// Gives up the login in progress, and goes back to asking for a name.
    pub fn cancel(&mut self) {
        if self.step != Step::Started {
            self.backend.cancel();
            self.step = Step::User;
        }
    }

    /// Takes a reply, answering again to the messages that ask nothing.
    fn advance(&mut self, mut reply: Reply) -> io::Result<()> {
        for _ in 0..MAX_MESSAGES {
            let note = match reply {
                Reply::Ready => {
                    self.step = Step::Ready;
                    return Ok(());
                }
                Reply::Started => {
                    self.step = Step::Started;
                    return Ok(());
                }
                Reply::Ask { prompt, secret } => {
                    self.step = Step::Asking { prompt, secret };
                    return Ok(());
                }
                Reply::Tell { text, error } => {
                    self.notes.push(Note::Pam { text, error });
                    reply = self.backend.answer(None)?;
                    continue;
                }
                Reply::Rejected => Note::Rejected,
                Reply::Failed(failure) => Note::Failed(failure),
            };
            // A refusal: it is told, and the login starts over.
            self.notes.push(note);
            self.cancel();
            return Ok(());
        }
        self.notes.push(Note::Failed(Failure::Words(
            "too many messages from PAM".to_owned(),
        )));
        self.cancel();
        Ok(())
    }
}

#[cfg(test)]
mod tests;
