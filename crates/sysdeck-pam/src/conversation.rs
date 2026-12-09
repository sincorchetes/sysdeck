//! What PAM asks while it works, and how the manager answers.
//!
//! PAM calls back in the middle of a step: it asks for a user name, a password, a code, and it
//! says things. The manager gives it a [`Conversation`] and PAM's questions go through it, to the
//! greeter and back.

use crate::Secret;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// A question whose answer may be shown as it is typed.
    Visible,
    /// A question whose answer must not be shown: a password.
    Hidden,
    Info,
    Error,
}

impl Style {
    /// Whether PAM waits for an answer. `Info` and `Error` only tell.
    pub fn asks(self) -> bool {
        matches!(self, Self::Visible | Self::Hidden)
    }
}

/// `Debug` shows an answer as `Secret(..)`: what was typed never reaches a log by this road.
#[derive(Debug)]
pub enum Reply {
    /// What PAM said asked for nothing: the reply to `Info` and `Error`.
    Nothing,
    /// The answer to a question. It is copied into the memory PAM will own, and this copy is
    /// wiped when it is dropped, right after.
    Answer(Secret),
    /// Stop: the step ends as a failure of the conversation.
    Cancel,
}

pub trait Conversation {
    /// One message of PAM. `text` is bytes: PAM's messages are not always UTF-8, so what is shown
    /// is cleaned by whoever shows it (lossily, with no control characters).
    ///
    /// The reply has to fit the style: an answer to a question, `Nothing` to a message. Any other
    /// is taken as a failure of the conversation.
    fn ask(&mut self, style: Style, text: &[u8]) -> Reply;
}

#[cfg(test)]
mod tests;
