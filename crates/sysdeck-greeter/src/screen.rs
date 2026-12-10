//! What the login screen holds and how it reacts to the keys. [`crate::view`] draws it; the
//! steps of the login itself are [`Login`]'s.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use sysdeck_entry::catalog::Session;

use crate::{
    backend::Backend,
    login::{Login, Step},
};

/// The most characters typed in one line: what [`Login`] takes at most.
const MAX_TYPED: usize = 1024;

pub struct Screen<G: Backend> {
    login: Login<G>,
    sessions: Vec<Session>,
    selected: usize,
    /// The user name or the answer being typed. Cleared as soon as it is sent.
    typed: String,
    /// Talking to greetd failed, so the login started over.
    lost: bool,
}

impl<G: Backend> Screen<G> {
    pub fn new(greetd: G, sessions: Vec<Session>) -> Self {
        Self {
            login: Login::new(greetd),
            sessions,
            selected: 0,
            typed: String::new(),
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
        &self.typed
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
            KeyCode::Backspace => {
                self.typed.pop();
            }
            KeyCode::Down | KeyCode::Tab => self.choose(1),
            KeyCode::Up | KeyCode::BackTab => self.choose(self.sessions.len().saturating_sub(1)),
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.typed.clear();
            }
            KeyCode::Char(c) if is_text(c, key.modifiers) => self.type_char(c),
            _ => {}
        }
    }

    fn type_char(&mut self, c: char) {
        let typing = matches!(self.login.step(), Step::User | Step::Asking { .. });
        if typing && self.typed.chars().count() < MAX_TYPED {
            self.typed.push(c);
        }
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
        let sent = match step {
            Step::User => self.login.begin(&self.typed),
            Step::Asking { .. } => self.login.answer(&self.typed),
            Step::Ready => match self.sessions.get(self.selected) {
                Some(session) => self.login.start(session),
                None => Ok(()),
            },
            Step::Started => Ok(()),
        };
        self.typed.clear();
        if sent.is_err() {
            self.lost = true;
            self.login.cancel();
        }
    }

    fn start_over(&mut self) {
        self.login.cancel();
        self.typed.clear();
    }
}

/// Text to be typed: a character with no control, and no key combination meant for the screen.
fn is_text(c: char, modifiers: KeyModifiers) -> bool {
    !c.is_control() && !modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
}

#[cfg(test)]
mod tests;
