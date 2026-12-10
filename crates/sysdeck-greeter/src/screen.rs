//! What the login screen holds and how it reacts to the keys. [`crate::view`] draws it; the
//! steps of the login itself are [`Login`]'s.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use sysdeck_entry::catalog::Session;
use sysdeck_pam::Secret;

use crate::{
    backend::Backend,
    login::{Login, Step},
};

pub struct Screen<G: Backend> {
    login: Login<G>,
    sessions: Vec<Session>,
    selected: usize,
    /// The user name or the answer being typed, in memory that is wiped. It is moved on when it
    /// is sent, never copied.
    typed: Secret,
    /// Characters typed past what a secret holds: what is then sent is refused, not cut.
    over: usize,
    /// Talking to greetd failed, so the login started over.
    lost: bool,
}

impl<G: Backend> Screen<G> {
    pub fn new(greetd: G, sessions: Vec<Session>) -> Self {
        Self {
            login: Login::new(greetd),
            sessions,
            selected: 0,
            typed: Secret::new(),
            over: 0,
            lost: false,
        }
    }

    pub fn login(&self) -> &Login<G> {
        &self.login
    }

    pub fn sessions(&self) -> &[Session] {
        &self.sessions
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn typed(&self) -> &str {
        text(&self.typed)
    }

    pub fn lost(&self) -> bool {
        self.lost
    }

    /// greetd took the session: the greeter has nothing left to do.
    pub fn is_done(&self) -> bool {
        *self.login.step() == Step::Started
    }

    pub fn key(&mut self, key: KeyEvent) {
        self.lost = false;
        match key.code {
            KeyCode::Enter => self.submit(),
            KeyCode::Esc => self.start_over(),
            KeyCode::Backspace => self.erase(),
            KeyCode::Down | KeyCode::Tab => self.choose(1),
            KeyCode::Up | KeyCode::BackTab => self.choose(self.sessions.len().saturating_sub(1)),
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => self.forget(),
            KeyCode::Char(c) if is_text(c, key.modifiers) => self.type_char(c),
            _ => {}
        }
    }

    fn type_char(&mut self, c: char) {
        if !matches!(self.login.step(), Step::User | Step::Asking { .. }) {
            return;
        }
        let mut bytes = [0; 4];
        let character = c.encode_utf8(&mut bytes).as_bytes();
        if self.over > 0 || self.typed.extend(character).is_err() {
            self.over = self.over.saturating_add(1);
        }
    }

    fn erase(&mut self) {
        if self.over > 0 {
            self.over -= 1;
            return;
        }
        let last = self.typed().chars().next_back().map_or(0, char::len_utf8);
        self.typed.truncate(self.typed.len() - last);
    }

    fn forget(&mut self) {
        self.typed.clear();
        self.over = 0;
    }

    /// Moves the choice of session `by` places forward, round the list.
    fn choose(&mut self, by: usize) {
        if *self.login.step() == Step::Ready && !self.sessions.is_empty() {
            self.selected = (self.selected + by) % self.sessions.len();
        }
    }

    /// Sends what is typed, or starts the session chosen. Whatever was typed is gone either
    /// way, so a password never stays on the screen's side longer than the step that asked it.
    fn submit(&mut self) {
        let step = self.login.step().clone();
        let too_long = self.over > 0;
        let sent = match step {
            Step::User => {
                let name = std::mem::take(&mut self.typed);
                self.login.begin(text(&name))
            }
            Step::Asking { .. } if too_long => {
                self.login.refuse();
                Ok(())
            }
            Step::Asking { .. } => self.login.answer(std::mem::take(&mut self.typed)),
            Step::Ready => match self.sessions.get(self.selected) {
                Some(session) => self.login.start(session),
                None => Ok(()),
            },
            Step::Started => Ok(()),
        };
        self.forget();
        if sent.is_err() {
            self.lost = true;
            self.login.cancel();
        }
    }

    fn start_over(&mut self) {
        self.login.cancel();
        self.forget();
    }
}

/// Only whole characters are added and erased, so what is typed is always text.
fn text(typed: &Secret) -> &str {
    std::str::from_utf8(typed.as_bytes()).unwrap_or_default()
}

/// Text to be typed: a character with no control, and no key combination meant for the screen.
fn is_text(c: char, modifiers: KeyModifiers) -> bool {
    !c.is_control() && !modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
}

#[cfg(test)]
mod tests;
