//! What is asked now, and what the keys do to it. Nothing here draws or talks to the bus.

use sysdeck_core::keyring::prompt::Kind;
use sysdeck_overlay::{Content, Key, Role};
use tokio::sync::oneshot;
use zeroize::Zeroizing;

use crate::words;

/// Most characters a password takes.
pub const MOST_TYPED: usize = 256;

/// A question that came from the keyring, and where its answer goes: the password, or `None`
/// when the user closed the box.
pub struct Question {
    pub kind: Kind,
    pub attempts_left: Option<u32>,
    /// The password of the login changed: the one asked for is the previous one.
    pub login_changed: bool,
    pub reply: oneshot::Sender<Option<Zeroizing<String>>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// The password, or the first of the two of a new keyring.
    First,
    /// The new password again.
    Again,
}

pub(crate) struct Active {
    pub(crate) kind: Kind,
    pub(crate) attempts_left: Option<u32>,
    pub(crate) login_changed: bool,
    pub(crate) stage: Stage,
    pub(crate) typed: Zeroizing<String>,
    first: Zeroizing<String>,
    pub(crate) mismatch: bool,
    reply: oneshot::Sender<Option<Zeroizing<String>>>,
}

#[derive(Default)]
pub struct Asking {
    pub(crate) active: Option<Active>,
}

impl Content for Asking {
    type Event = Question;
    const NAMESPACE: &'static str = "sysdeck-keyring-prompt";

    fn event(&mut self, question: Question) -> bool {
        if self.active.is_some() {
            // One question at a time: the keyring does not send a second, and if it did, the
            // one on the screen is not taken from the user.
            let _ = question.reply.send(None);
            return false;
        }
        self.active = Some(Active {
            kind: question.kind,
            attempts_left: question.attempts_left,
            login_changed: question.login_changed,
            stage: Stage::First,
            typed: Zeroizing::default(),
            first: Zeroizing::default(),
            mismatch: false,
            reply: question.reply,
        });
        true
    }

    fn key(&mut self, key: Key) -> bool {
        let Some(active) = &mut self.active else {
            return false;
        };
        match key {
            Key::Char(c) => {
                if active.typed.chars().count() < MOST_TYPED {
                    active.typed.push(c);
                }
            }
            Key::Backspace => {
                active.typed.pop();
            }
            Key::Escape => {
                if let Some(active) = self.active.take() {
                    let _ = active.reply.send(None);
                }
            }
            Key::Enter => return self.accept(),
        }
        true
    }

    fn lines(&self) -> Option<Vec<(String, Role)>> {
        self.active.as_ref().map(words::words)
    }
}

impl Asking {
    /// Enter: sends what is typed, or, for a new password, asks it again first.
    fn accept(&mut self) -> bool {
        let Some(active) = &mut self.active else {
            return false;
        };
        if active.typed.is_empty() {
            return false;
        }
        active.mismatch = false;
        match (active.kind, active.stage) {
            (Kind::Create, Stage::First) => {
                active.first = std::mem::take(&mut active.typed);
                active.stage = Stage::Again;
            }
            (Kind::Create, Stage::Again) if *active.typed != *active.first => {
                active.typed.clear();
                active.first.clear();
                active.stage = Stage::First;
                active.mismatch = true;
            }
            _ => {
                if let Some(active) = self.active.take() {
                    let _ = active.reply.send(Some(active.typed));
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests;
