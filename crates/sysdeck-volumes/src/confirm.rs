//! The questions asked before something is changed: a yes, or the name of what is to be
//! destroyed, typed.

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{LineForm, LineOutcome};

pub enum Confirm<A> {
    /// A yes or no, drawn in the line below as `question`.
    Yes { question: String, action: A },
    /// The name of what is to be destroyed, typed.
    Typed {
        expected: String,
        action: A,
        form: LineForm,
    },
}

pub enum Answer<A> {
    Open,
    Cancelled,
    Send(A),
    /// What was typed is not what was asked for.
    Wrong,
}

impl<A: Clone> Confirm<A> {
    pub fn yes(question: String, action: A) -> Self {
        Self::Yes { question, action }
    }

    pub fn typed(expected: String, action: A, question: &str) -> Self {
        let form = LineForm::new(t!("confirm_title"), question.to_owned());
        Self::Typed {
            expected,
            action,
            form,
        }
    }

    /// The question of a yes or no, for the line below.
    pub fn question(&self) -> Option<&str> {
        match self {
            Self::Yes { question, .. } => Some(question),
            Self::Typed { .. } => None,
        }
    }

    pub fn draw(&self, frame: &mut Frame, area: Rect) {
        if let Self::Typed { form, .. } = self {
            form.draw(frame, area);
        }
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Answer<A> {
        match self {
            Self::Yes { action, .. } => {
                if code == KeyCode::Char('y') {
                    Answer::Send(action.clone())
                } else {
                    Answer::Cancelled
                }
            }
            Self::Typed {
                expected,
                action,
                form,
            } => match form.handle_key(code) {
                LineOutcome::Open => Answer::Open,
                LineOutcome::Cancelled => Answer::Cancelled,
                LineOutcome::Submit(text) if text.trim() == expected => {
                    Answer::Send(action.clone())
                }
                LineOutcome::Submit(_) => Answer::Wrong,
            },
        }
    }
}

#[cfg(test)]
mod tests;
