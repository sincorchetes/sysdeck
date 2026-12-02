//! The form where the options of a VPN plugin are edited: a list of `name = value`.
//!
//! Plugins have options of their own (OpenVPN, fortisslvpn, strongSwan...), so the list
//! is not interpreted, only checked by `sysdeck_core::vpn_options` before it is sent.

use crossterm::event::KeyCode;
use sysdeck_core::vpn_options::{self, Invalid, MAX_KEY, MAX_OPTIONS, MAX_VALUE, Options};

/// What the user is doing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    /// Moving over the list.
    Browse,
    /// Typing the value of the option under the cursor.
    Value(String),
    /// Typing the name of a new option.
    NewKey(String),
    /// Typing the value of a new option.
    NewValue { key: String, typed: String },
    /// Waiting for a yes to save.
    Confirm,
}

/// What a key did to the form.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Open,
    Cancelled,
    /// The options to save.
    Apply(Options),
}

pub struct OptionsForm {
    /// The name of the VPN, for the title.
    pub name: String,
    pub options: Options,
    pub cursor: usize,
    pub mode: Mode,
    /// Why the last key was not taken.
    pub refusal: Option<Invalid>,
}

impl OptionsForm {
    pub fn new(name: String, options: Options) -> Self {
        Self {
            name,
            options,
            cursor: 0,
            mode: Mode::Browse,
            refusal: None,
        }
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Outcome {
        self.refusal = None;
        match std::mem::replace(&mut self.mode, Mode::Browse) {
            Mode::Browse => return self.browse(code),
            Mode::Value(typed) => self.value(typed, code),
            Mode::NewKey(typed) => self.new_key(typed, code),
            Mode::NewValue { key, typed } => self.new_value(key, typed, code),
            Mode::Confirm => {
                if code == KeyCode::Char('y') {
                    return Outcome::Apply(self.options.clone());
                }
            }
        }
        Outcome::Open
    }

    fn browse(&mut self, code: KeyCode) -> Outcome {
        match code {
            KeyCode::Esc => return Outcome::Cancelled,
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::Enter | KeyCode::Char('e') => {
                if let Some((_, value)) = self.options.get(self.cursor) {
                    self.mode = Mode::Value(value.clone());
                }
            }
            KeyCode::Char('a') => self.mode = Mode::NewKey(String::new()),
            KeyCode::Char('d') if self.cursor < self.options.len() => {
                self.options.remove(self.cursor);
                self.cursor = self.cursor.min(self.options.len().saturating_sub(1));
            }
            KeyCode::Char('s') => self.review(),
            _ => {}
        }
        Outcome::Open
    }

    fn step(&mut self, delta: isize) {
        let last = self.options.len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(delta).min(last);
    }

    /// Asks for a yes if the options can be saved, and says why not if they cannot.
    fn review(&mut self) {
        match vpn_options::validate(&self.options) {
            Ok(()) => self.mode = Mode::Confirm,
            Err(refusal) => self.refusal = Some(refusal),
        }
    }

    fn value(&mut self, mut typed: String, code: KeyCode) {
        match code {
            KeyCode::Enter => {
                if let Some(option) = self.options.get_mut(self.cursor) {
                    option.1 = typed;
                }
            }
            KeyCode::Esc => {}
            _ => {
                edit_value(&mut typed, code);
                self.mode = Mode::Value(typed);
            }
        }
    }

    fn new_key(&mut self, mut typed: String, code: KeyCode) {
        match code {
            KeyCode::Enter if self.options.len() >= MAX_OPTIONS => {
                self.refusal = Some(Invalid::TooMany)
            }
            KeyCode::Enter if !vpn_options::is_key(&typed) => {
                self.refusal = Some(Invalid::Key);
                self.mode = Mode::NewKey(typed);
            }
            KeyCode::Enter if self.options.iter().any(|(key, _)| *key == typed) => {
                self.refusal = Some(Invalid::Duplicate);
                self.mode = Mode::NewKey(typed);
            }
            KeyCode::Enter => {
                self.mode = Mode::NewValue {
                    key: typed,
                    typed: String::new(),
                };
            }
            KeyCode::Esc => {}
            KeyCode::Backspace => {
                typed.pop();
                self.mode = Mode::NewKey(typed);
            }
            KeyCode::Char(c) => {
                if typed.chars().count() < MAX_KEY
                    && (c.is_ascii_alphanumeric() || "-_.".contains(c))
                {
                    typed.push(c);
                }
                self.mode = Mode::NewKey(typed);
            }
            _ => self.mode = Mode::NewKey(typed),
        }
    }

    fn new_value(&mut self, key: String, mut typed: String, code: KeyCode) {
        match code {
            KeyCode::Enter => {
                self.options.push((key, typed));
                self.cursor = self.options.len() - 1;
            }
            KeyCode::Esc => {}
            _ => {
                edit_value(&mut typed, code);
                self.mode = Mode::NewValue { key, typed };
            }
        }
    }
}

/// Types into a value: any printable character, bounded.
fn edit_value(typed: &mut String, code: KeyCode) {
    match code {
        KeyCode::Backspace => {
            typed.pop();
        }
        KeyCode::Char(c) if !c.is_control() && typed.chars().count() < MAX_VALUE => typed.push(c),
        _ => {}
    }
}

#[cfg(test)]
mod tests;
