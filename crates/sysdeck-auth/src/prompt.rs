//! The password prompt: what the polkit agent asks of the user and what they have
//! typed so far. While a request is being served it takes every key, so a `q` typed
//! in a password does not quit the program.

use sysdeck_core::typed::Typed;
use tokio::sync::oneshot;

use crate::{Ask, Challenge};

/// How many messages from PAM stay on screen.
const NOTICES_SHOWN: usize = 3;

/// A key pressed on the prompt, whatever the screen reads keys with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Backspace,
    Enter,
    Escape,
    Other,
}

/// A question from PAM waiting for text.
#[derive(Debug)]
pub struct Question {
    pub text: String,
    /// Whether what is typed may be shown.
    pub echo: bool,
    reply: oneshot::Sender<Option<Typed>>,
}

/// A message from PAM for the user to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    pub error: bool,
}

/// One authentication request polkit asked for. What was typed is a password: it is in no
/// `Debug` of this, so that a log line or the message of a panic never has it.
pub struct Request {
    pub challenge: Challenge,
    /// `None` while the helper has not asked anything yet, or is checking the answer.
    pub question: Option<Question>,
    pub typed: Typed,
    pub notices: Vec<Notice>,
    /// Set after a wrong answer.
    pub attempts_left: Option<usize>,
}

impl std::fmt::Debug for Request {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Request")
            .field("challenge", &self.challenge)
            .field("question", &self.question)
            .field("typed", &self.typed)
            .field("notices", &self.notices)
            .field("attempts_left", &self.attempts_left)
            .finish()
    }
}

#[derive(Debug, Default)]
pub struct Prompt {
    request: Option<Request>,
}

impl Prompt {
    pub fn request(&self) -> Option<&Request> {
        self.request.as_ref()
    }

    pub fn is_active(&self) -> bool {
        self.request.is_some()
    }

    /// Takes what the agent says it needs.
    pub fn apply(&mut self, ask: Ask) {
        match (ask, &mut self.request) {
            (Ask::Begin(challenge), _) => {
                self.request = Some(Request {
                    challenge,
                    question: None,
                    typed: Typed::new(),
                    notices: vec![],
                    attempts_left: None,
                });
            }
            (Ask::Prompt { text, echo, reply }, Some(request)) => {
                request.typed.clear();
                request.question = Some(Question { text, echo, reply });
            }
            // A question nobody can see cannot be answered: that is giving up.
            (Ask::Prompt { reply, .. }, None) => {
                let _ = reply.send(None);
            }
            (Ask::Notice { text, error }, Some(request)) => {
                request.notices.push(Notice { text, error });
                let surplus = request.notices.len().saturating_sub(NOTICES_SHOWN);
                request.notices.drain(..surplus);
            }
            (Ask::Failed { attempts_left }, Some(request)) => {
                request.attempts_left = Some(attempts_left);
                request.notices.clear();
            }
            (Ask::Notice { .. } | Ask::Failed { .. }, None) => {}
            (Ask::End, _) => self.request = None,
        }
    }

    /// Handles a key if a request is on screen; `false` means it was not for the prompt.
    /// Enter answers, Esc gives up (or hides the prompt if nothing is being asked).
    pub fn handle_key(&mut self, code: Key) -> bool {
        let Some(request) = &mut self.request else {
            return false;
        };
        let mut hide = false;
        match code {
            Key::Char(c) if request.question.is_some() => {
                // One that is not taken (no room left, a control character) is dropped.
                request.typed.push(c);
            }
            Key::Backspace => {
                request.typed.pop();
            }
            Key::Enter => {
                if let Some(question) = request.question.take() {
                    let _ = question.reply.send(Some(request.typed.take()));
                }
            }
            Key::Escape => match request.question.take() {
                Some(question) => {
                    request.typed.clear();
                    let _ = question.reply.send(None);
                }
                None => hide = true,
            },
            _ => {}
        }
        if hide {
            self.request = None;
        }
        true
    }
}

#[cfg(test)]
mod tests;
