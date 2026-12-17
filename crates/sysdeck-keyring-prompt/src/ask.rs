//! What is asked now, and what the keys do to it. Nothing here draws or talks to the bus.

use sysdeck_core::keyring::prompt::{Action, Kind, Verdict};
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
    /// Of an `allow` question: which program asks, and for what.
    pub wants: Option<Wants>,
    pub reply: oneshot::Sender<Option<Zeroizing<String>>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wants {
    pub program: String,
    pub action: Action,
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
    pub(crate) wants: Option<Wants>,
    /// The answer to an `allow` question that is chosen and not yet accepted.
    pub(crate) chosen: Option<Verdict>,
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
            wants: question.wants,
            chosen: None,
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
            Key::Char(c) if active.kind == Kind::Allow => {
                // Nothing typed is a password here: a digit chooses, and Enter accepts.
                if let Some(verdict) = Self::choice(c) {
                    active.chosen = Some(verdict);
                }
            }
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
            Key::Up | Key::Down | Key::Tab => return false,
        }
        true
    }

    fn lines(&self) -> Option<Vec<(String, Role)>> {
        self.active.as_ref().map(words::words)
    }
}

impl Asking {
    /// The answer that a key chooses, in the order the box lists them.
    fn choice(c: char) -> Option<Verdict> {
        match c {
            '1' => Some(Verdict::Once),
            '2' => Some(Verdict::Always),
            '3' => Some(Verdict::Never),
            _ => None,
        }
    }

    /// Enter on an `allow` question sends what was chosen; with nothing chosen it does nothing,
    /// so a stray Enter never answers.
    fn accept_choice(&mut self) -> bool {
        let Some(verdict) = self.active.as_ref().and_then(|active| active.chosen) else {
            return false;
        };
        if let Some(active) = self.active.take() {
            let _ = active
                .reply
                .send(Some(Zeroizing::new(verdict.word().to_owned())));
        }
        true
    }

    /// Enter: sends what is typed, or, for a new password, asks it again first.
    fn accept(&mut self) -> bool {
        let Some(active) = &mut self.active else {
            return false;
        };
        if active.kind == Kind::Allow {
            return self.accept_choice();
        }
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
