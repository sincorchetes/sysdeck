//! The form where a network that does not announce its name is joined: its name, how it
//! protects itself and its password, as typed so far.

use crossterm::event::KeyCode;

use crate::{
    model::{MAX_PASSPHRASE, Secret, Security},
    nm::Command,
    prompt::Outcome,
};

/// Longest name WiFi allows, in bytes.
pub const MAX_SSID: usize = 32;
/// What can be chosen. The ones that log in (802.1X) go on to the form of the login.
const SECURITIES: [Security; 7] = [
    Security::Wpa2,
    Security::Wpa3,
    Security::Wep,
    Security::Owe,
    Security::Open,
    Security::Enterprise,
    Security::Wpa3Enterprise,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Name,
    Security,
    Password,
}

/// Why Enter did not join.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    BadName,
    BadPassword,
}

pub struct HiddenForm {
    interface: String,
    pub name: String,
    pub security: Security,
    typed: String,
    pub focus: Field,
    pub refusal: Option<Refusal>,
}

impl HiddenForm {
    pub fn new(interface: String) -> Self {
        Self {
            interface,
            name: String::new(),
            security: SECURITIES[0],
            typed: String::new(),
            focus: Field::Name,
            refusal: None,
        }
    }

    /// How many characters of the password were typed; the password is never shown.
    pub fn typed_len(&self) -> usize {
        self.typed.len()
    }

    /// The fields on screen: a network that asks for no password has no such row.
    pub fn fields(&self) -> &'static [Field] {
        if self.security.needs_secret() {
            &[Field::Name, Field::Security, Field::Password]
        } else {
            &[Field::Name, Field::Security]
        }
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Outcome {
        self.refusal = None;
        match code {
            KeyCode::Enter => return self.submit(),
            KeyCode::Esc => return Outcome::Cancelled,
            KeyCode::Tab | KeyCode::Down => self.move_focus(1),
            KeyCode::BackTab | KeyCode::Up => self.move_focus(-1),
            KeyCode::Left => self.choose(-1),
            KeyCode::Right => self.choose(1),
            KeyCode::Char(' ') if self.focus == Field::Security => self.choose(1),
            KeyCode::Char(c) => self.type_char(c),
            KeyCode::Backspace => {
                self.text().pop();
            }
            _ => {}
        }
        Outcome::Open
    }

    fn move_focus(&mut self, delta: isize) {
        let fields = self.fields();
        let at = fields.iter().position(|f| *f == self.focus).unwrap_or(0);
        self.focus = fields[around(at, delta, fields.len())];
    }

    fn choose(&mut self, delta: isize) {
        if self.focus != Field::Security {
            return;
        }
        let at = SECURITIES
            .iter()
            .position(|s| *s == self.security)
            .unwrap_or(0);
        self.security = SECURITIES[around(at, delta, SECURITIES.len())];
    }

    fn text(&mut self) -> &mut String {
        match self.focus {
            Field::Password => &mut self.typed,
            _ => &mut self.name,
        }
    }

    fn type_char(&mut self, c: char) {
        let (limit, typable) = match self.focus {
            Field::Name => (MAX_SSID, !c.is_control()),
            Field::Password => (MAX_PASSPHRASE, c.is_ascii_graphic() || c == ' '),
            Field::Security => return,
        };
        let text = self.text();
        if typable && text.len() + c.len_utf8() <= limit {
            text.push(c);
        }
    }

    fn submit(&mut self) -> Outcome {
        if self.name.is_empty() {
            self.refusal = Some(Refusal::BadName);
            self.focus = Field::Name;
            return Outcome::Open;
        }
        if matches!(
            self.security,
            Security::Enterprise | Security::Wpa3Enterprise
        ) {
            return Outcome::NeedsLogin {
                interface: self.interface.clone(),
                name: self.name.clone(),
                security: self.security,
            };
        }
        let password = if self.security.needs_secret() {
            let Some(password) = Secret::for_security(self.security, &self.typed) else {
                self.refusal = Some(Refusal::BadPassword);
                self.focus = Field::Password;
                return Outcome::Open;
            };
            Some(password)
        } else {
            None
        };
        self.typed.clear();
        Outcome::Submit(Command::JoinHidden {
            interface: self.interface.clone(),
            name: self.name.clone(),
            security: self.security,
            password,
            keep: false,
        })
    }
}

/// `at` moved by one step (`delta` is 1 or -1) in a ring of `len` places.
pub(crate) fn around(at: usize, delta: isize, len: usize) -> usize {
    (at + len).saturating_add_signed(delta) % len
}

#[cfg(test)]
mod tests;
