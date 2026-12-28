//! The connection with the greeter, and PAM's questions relayed over it.
//!
//! PAM calls back in the middle of a step and owns what it is given, so the connection is shared:
//! the dialogue reads and writes it between the steps, and PAM's conversation during them, never
//! both at once. When the conversation cannot go on (the greeter gave up, or said something that
//! does not fit) PAM only learns that it was cancelled; why is kept here for the dialogue.

use std::{
    cell::RefCell,
    io::{Read, Write},
    rc::Rc,
};

use sysdeck_entry::protocol::{Event, MAX_TEXT, ProtocolError, Request};
use sysdeck_pam::{Conversation, Reply, Secret, Style};

/// Why the conversation stopped before PAM was done.
pub(crate) enum Interrupt {
    /// The greeter gave up this attempt.
    Cancelled,
    /// The connection can no longer be trusted or used: it is to be closed.
    Broken(ProtocolError),
}

impl From<Interrupt> for ProtocolError {
    fn from(interrupt: Interrupt) -> Self {
        match interrupt {
            Interrupt::Cancelled => Self::Malformed("the login was cancelled"),
            Interrupt::Broken(error) => error,
        }
    }
}

struct Wire<S> {
    link: S,
    interrupt: Option<Interrupt>,
    password: Password,
}

/// The password of the login, for the one thing that is done with it besides PAM: handing it to
/// the keyring of the user (`docs/design/keyring.md`, "Stage 6"). **It is the answer to the one
/// hidden question of an attempt, and only if there was exactly one**: a login with a second
/// hidden question (a token, a new password) has no answer that can be taken for the password.
/// Nothing is kept unless it was asked for, and a copy is a `Secret`, wiped when dropped.
#[derive(Default)]
struct Password {
    keep: bool,
    hidden_answers: usize,
    first: Option<Secret>,
}

impl Password {
    fn note(&mut self, answer: &Secret) {
        if !self.keep {
            return;
        }
        self.hidden_answers = self.hidden_answers.saturating_add(1);
        self.first = if self.hidden_answers == 1 {
            Secret::from_bytes(answer.as_bytes()).ok()
        } else {
            None
        };
    }

    fn forget(&mut self) {
        self.hidden_answers = 0;
        self.first = None;
    }

    fn take(&mut self) -> Option<Secret> {
        let password = self.first.take().filter(|_| self.hidden_answers == 1);
        self.forget();
        password
    }
}

/// `link` must not buffer: a buffer would keep a copy of an answer (see the protocol).
pub(crate) struct Greeter<S>(Rc<RefCell<Wire<S>>>);

impl<S> Clone for Greeter<S> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<S: Read + Write> Greeter<S> {
    pub(crate) fn new(link: S) -> Self {
        Self(Rc::new(RefCell::new(Wire {
            link,
            interrupt: None,
            password: Password::default(),
        })))
    }

    /// Whether the answer to the one hidden question of an attempt is kept, to be taken.
    pub(crate) fn keep_password(&self, keep: bool) {
        self.0.borrow_mut().password.keep = keep;
    }

    /// A new attempt: what was kept of the last is wiped.
    pub(crate) fn forget_password(&self) {
        self.0.borrow_mut().password.forget();
    }

    /// The password of the attempt that was just authorized, if it can be known: the answer to its
    /// one hidden question. Taken, so that it is held by one place only.
    pub(crate) fn take_password(&self) -> Option<Secret> {
        self.0.borrow_mut().password.take()
    }

    pub(crate) fn send(&self, event: &Event) -> Result<(), ProtocolError> {
        event.write(&mut self.0.borrow_mut().link)
    }

    pub(crate) fn receive(&self) -> Result<Request, ProtocolError> {
        Request::read(&mut self.0.borrow_mut().link)
    }

    /// Why the last conversation stopped, if it did; the next one starts clean.
    pub(crate) fn take_interrupt(&self) -> Option<Interrupt> {
        self.0.borrow_mut().interrupt.take()
    }

    fn relay(&self, style: Style, text: &[u8]) -> Result<Reply, Interrupt> {
        let text = shown(text);
        let event = if style.asks() {
            Event::Prompt {
                secret: style == Style::Hidden,
                text,
            }
        } else {
            Event::Notice {
                error: style == Style::Error,
                text,
            }
        };
        self.send(&event).map_err(Interrupt::Broken)?;
        match (self.receive().map_err(Interrupt::Broken)?, style.asks()) {
            (Request::Answer(Some(secret)), true) => {
                if style == Style::Hidden {
                    self.0.borrow_mut().password.note(&secret);
                }
                Ok(Reply::Answer(secret))
            }
            (Request::Answer(None), false) => Ok(Reply::Nothing),
            (Request::Cancel, _) => Err(Interrupt::Cancelled),
            _ => Err(Interrupt::Broken(ProtocolError::Malformed(
                "a reply that does not fit what was asked",
            ))),
        }
    }
}

impl<S: Read + Write> Conversation for Greeter<S> {
    fn ask(&mut self, style: Style, text: &[u8]) -> Reply {
        // A module may go on asking after a cancel: the greeter is not asked again.
        if self.0.borrow().interrupt.is_some() {
            return Reply::Cancel;
        }
        self.relay(style, text).unwrap_or_else(|interrupt| {
            self.0.borrow_mut().interrupt = Some(interrupt);
            Reply::Cancel
        })
    }
}

/// A message of PAM as it may be shown: text, with no control characters, that fits the protocol.
fn shown(text: &[u8]) -> String {
    let mut shown = String::new();
    for c in String::from_utf8_lossy(text)
        .chars()
        .filter(|c| !c.is_control())
    {
        if shown.len().saturating_add(c.len_utf8()) > MAX_TEXT {
            break;
        }
        shown.push(c);
    }
    shown
}

#[cfg(test)]
mod tests;
