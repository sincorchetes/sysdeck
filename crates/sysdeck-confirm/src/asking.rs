//! The question and its two answers. "Do not record" is the first and the one that is chosen when
//! the box opens, so Enter alone is no; Escape is no whatever is chosen. The answer is one byte,
//! `y` or `n`, written once to where the compositor reads it, and the box goes.

use std::io::Write;
use std::time::{Duration, Instant};

use sysdeck_overlay::{Content, Key, Role};

use crate::cli::Asked;
use crate::words::words;

/// The two answers, in the order they are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Choice {
    #[default]
    No,
    Yes,
}

impl Choice {
    fn other(self) -> Self {
        match self {
            Self::No => Self::Yes,
            Self::Yes => Self::No,
        }
    }

    fn byte(self) -> u8 {
        match self {
            Self::No => b'n',
            Self::Yes => b'y',
        }
    }
}

/// What is asked, the answer that is chosen, and where it goes. With where it goes it holds what
/// keeps the box open (the sender of the screen's channel): both are let go of with the answer,
/// which tells the screen that there is nothing left to show.
pub struct Asking<W, O> {
    asked: Asked,
    chosen: Choice,
    waiting: Option<(W, O)>,
    /// When the box takes keys: before it, a key was meant for the window that had them.
    ready_at: Instant,
}

/// How long the box takes no key after it opens, but Escape, which is no. It takes the keyboard
/// as it comes up, and Down (or Tab) and Enter, a common pair in a terminal or a form, said yes
/// to a box that the user had not seen (finding A-45 of the audit of 2026-12-29).
pub const GRACE: Duration = Duration::from_secs(1);

impl<W: Write, O> Asking<W, O> {
    pub fn new(asked: Asked, answer: W, open: O) -> Self {
        let now = Instant::now();
        Self {
            asked,
            chosen: Choice::default(),
            waiting: Some((answer, open)),
            ready_at: now.checked_add(GRACE).unwrap_or(now),
        }
    }

    /// A box that takes keys at once: for the tests of what the keys do.
    #[cfg(test)]
    pub(crate) fn at_once(mut self) -> Self {
        self.ready_at = Instant::now();
        self
    }

    fn choose(&mut self, choice: Choice) -> bool {
        let changed = self.waiting.is_some() && self.chosen != choice;
        if changed {
            self.chosen = choice;
        }
        changed
    }

    /// Writes the answer, once: a key that comes after it finds nothing to write to.
    fn answer(&mut self, choice: Choice) -> bool {
        let Some((mut answer, _open)) = self.waiting.take() else {
            return false;
        };
        // If the compositor is gone there is nobody to tell, and nothing is recorded.
        let _ = answer.write_all(&[choice.byte()]);
        let _ = answer.flush();
        true
    }
}

impl<W: Write + 'static, O: 'static> Content for Asking<W, O> {
    type Event = ();
    const NAMESPACE: &'static str = "sysdeck-confirm";

    /// The one thing it is told is that it is there to be drawn: true while the question is open.
    fn event(&mut self, (): ()) -> bool {
        self.waiting.is_some()
    }

    fn key(&mut self, key: Key) -> bool {
        if key != Key::Escape && Instant::now() < self.ready_at {
            return false;
        }
        match key {
            Key::Up => self.choose(Choice::No),
            Key::Down => self.choose(Choice::Yes),
            Key::Tab => self.choose(self.chosen.other()),
            Key::Enter => self.answer(self.chosen),
            Key::Escape => self.answer(Choice::No),
            Key::Char(_) | Key::Backspace => false,
        }
    }

    fn lines(&self) -> Option<Vec<(String, Role)>> {
        self.waiting
            .as_ref()
            .map(|_| words(self.asked, self.chosen))
    }
}

#[cfg(test)]
mod tests;
