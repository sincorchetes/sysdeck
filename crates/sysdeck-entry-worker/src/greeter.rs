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
use sysdeck_pam::{Conversation, Reply, Style};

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
        })))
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
            (Request::Answer(Some(secret)), true) => Ok(Reply::Answer(secret)),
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
        if shown.len() + c.len_utf8() > MAX_TEXT {
            break;
        }
        shown.push(c);
    }
    shown
}

#[cfg(test)]
mod tests;
