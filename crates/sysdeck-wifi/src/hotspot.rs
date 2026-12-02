//! The form where this machine's connection is shared through a hotspot of its own: the
//! name, how it is protected, its password and its band.

use crossterm::event::KeyCode;

use crate::{
    hidden::{MAX_SSID, around},
    model::{HotspotBand, MAX_PASSPHRASE, Secret, Security},
    nm::Command,
    prompt::Outcome,
};

/// What is offered. A hotspot is always protected: an open one would hand the connection
/// to whoever is in range.
const SECURITIES: [Security; 2] = [Security::Wpa2, Security::Wpa3];
const BANDS: [HotspotBand; 2] = [HotspotBand::Ghz24, HotspotBand::Ghz5];
/// The name it starts with.
const DEFAULT_NAME: &str = "sysdeck";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Name,
    Security,
    Password,
    Band,
}

pub const FIELDS: [Field; 4] = [Field::Name, Field::Security, Field::Password, Field::Band];

/// Why Enter did not start it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    BadName,
    BadPassword,
}

pub struct HotspotForm {
    interface: String,
    pub name: String,
    pub security: Security,
    typed: String,
    pub band: HotspotBand,
    pub focus: Field,
    pub refusal: Option<Refusal>,
}

impl HotspotForm {
    pub fn new(interface: String) -> Self {
        Self {
            interface,
            name: DEFAULT_NAME.to_owned(),
            security: SECURITIES[0],
            typed: String::new(),
            band: BANDS[0],
            focus: Field::Password,
            refusal: None,
        }
    }

    /// How many characters of the password were typed; it is never shown.
    pub fn typed_len(&self) -> usize {
        self.typed.len()
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Outcome {
        self.refusal = None;
        match code {
            KeyCode::Enter => return self.submit(),
            KeyCode::Esc => return Outcome::Cancelled,
            KeyCode::Tab | KeyCode::Down => self.move_focus(1),
            KeyCode::BackTab | KeyCode::Up => self.move_focus(-1),
            KeyCode::Right => self.choose(1),
            KeyCode::Left => self.choose(-1),
            KeyCode::Char(' ') if self.is_choice() => self.choose(1),
            KeyCode::Char(c) => self.type_char(c),
            KeyCode::Backspace => {
                if let Some(text) = self.text() {
                    text.pop();
                }
            }
            _ => {}
        }
        Outcome::Open
    }

    fn is_choice(&self) -> bool {
        matches!(self.focus, Field::Security | Field::Band)
    }

    fn move_focus(&mut self, delta: isize) {
        let at = FIELDS.iter().position(|f| *f == self.focus).unwrap_or(0);
        self.focus = FIELDS[around(at, delta, FIELDS.len())];
    }

    fn choose(&mut self, delta: isize) {
        match self.focus {
            Field::Security => {
                let at = SECURITIES
                    .iter()
                    .position(|s| *s == self.security)
                    .unwrap_or(0);
                self.security = SECURITIES[around(at, delta, SECURITIES.len())];
            }
            Field::Band => {
                let at = BANDS.iter().position(|b| *b == self.band).unwrap_or(0);
                self.band = BANDS[around(at, delta, BANDS.len())];
            }
            Field::Name | Field::Password => {}
        }
    }

    fn text(&mut self) -> Option<&mut String> {
        match self.focus {
            Field::Name => Some(&mut self.name),
            Field::Password => Some(&mut self.typed),
            _ => None,
        }
    }

    fn type_char(&mut self, c: char) {
        let (limit, typable) = match self.focus {
            Field::Name => (MAX_SSID, !c.is_control()),
            Field::Password => (MAX_PASSPHRASE, c.is_ascii_graphic() || c == ' '),
            _ => return,
        };
        if let Some(text) = self.text()
            && typable
            && text.len() + c.len_utf8() <= limit
        {
            text.push(c);
        }
    }

    fn submit(&mut self) -> Outcome {
        if self.name.is_empty() {
            self.refusal = Some(Refusal::BadName);
            self.focus = Field::Name;
            return Outcome::Open;
        }
        let Some(password) = Secret::for_security(Security::Wpa2, &self.typed) else {
            self.refusal = Some(Refusal::BadPassword);
            self.focus = Field::Password;
            return Outcome::Open;
        };
        self.typed.clear();
        Outcome::Submit(Command::StartHotspot {
            interface: self.interface.clone(),
            name: self.name.clone(),
            security: self.security,
            password,
            band: self.band,
        })
    }
}

#[cfg(test)]
mod tests;
