//! The question the user answers to join a protected network: its password, as typed so far.

use crossterm::event::KeyCode;

use crate::{
    model::{MAX_PASSPHRASE, Secret, Security},
    nm::Command,
};

/// What a key did to the question.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Still on screen.
    Open,
    /// The user gave up.
    Cancelled,
    /// A password that WPA accepts was given: this is what to ask NetworkManager.
    Submit(Command),
    /// The network logs in (802.1X): the form of the login comes next, for this name.
    NeedsLogin {
        interface: String,
        name: String,
        security: Security,
    },
}

pub struct Prompt {
    /// The name of the network, for the title.
    pub network: String,
    interface: String,
    access_point: String,
    security: Security,
    typed: String,
    /// The last Enter found a password WPA would not accept.
    pub refused: bool,
}

impl Prompt {
    pub fn new(
        network: String,
        interface: String,
        access_point: String,
        security: Security,
    ) -> Self {
        Self {
            network,
            interface,
            access_point,
            security,
            typed: String::new(),
            refused: false,
        }
    }

    pub fn security(&self) -> Security {
        self.security
    }

    /// How many characters were typed; the password itself is never shown.
    pub fn typed_len(&self) -> usize {
        self.typed.len()
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Outcome {
        match code {
            KeyCode::Char(c) if is_typable(c) && self.typed.len() < MAX_PASSPHRASE => {
                self.typed.push(c);
                self.refused = false;
            }
            KeyCode::Backspace => {
                self.typed.pop();
                self.refused = false;
            }
            KeyCode::Enter => return self.submit(),
            KeyCode::Esc => return Outcome::Cancelled,
            _ => {}
        }
        Outcome::Open
    }

    fn submit(&mut self) -> Outcome {
        let Some(password) = Secret::for_security(self.security, &self.typed) else {
            self.refused = true;
            return Outcome::Open;
        };
        self.typed.clear();
        Outcome::Submit(Command::Join {
            interface: self.interface.clone(),
            access_point: self.access_point.clone(),
            security: self.security,
            password: Some(password),
            keep: false,
        })
    }
}

fn is_typable(c: char) -> bool {
    c.is_ascii_graphic() || c == ' '
}

#[cfg(test)]
mod tests;
