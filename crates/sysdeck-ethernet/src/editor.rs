//! The form where the IPv4 settings of an interface are edited: what is typed, which field
//! has the focus, and what each key does. Drawing is in [`crate::editor_draw`].

use crossterm::event::KeyCode;
use sysdeck_core::netconf::{
    self, ConfigError, Ipv4Settings, Method, ParseError, format_addresses, format_ips,
    format_routes,
};

use crate::nm::Command;

/// Longest text taken in a field, in characters.
pub const MAX_TEXT: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Method,
    Addresses,
    Gateway,
    Dns,
    IgnoreAutoDns,
    Routes,
    NeverDefault,
}

pub const FIELDS: [Field; 7] = [
    Field::Method,
    Field::Addresses,
    Field::Gateway,
    Field::Dns,
    Field::IgnoreAutoDns,
    Field::Routes,
    Field::NeverDefault,
];

/// The methods the user can pick, in the order the keys cycle through them.
const METHODS: [Method; 4] = [
    Method::Auto,
    Method::Manual,
    Method::LinkLocal,
    Method::Disabled,
];

/// What is being edited: the interface, and the profile that holds its settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub interface: String,
    pub name: String,
    pub profile: String,
}

/// Why what was typed cannot be applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Issue {
    Parse(Field, ParseError),
    Config(ConfigError),
}

/// What a key did to the form.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Still on screen.
    Open,
    Cancelled,
    /// Confirmed: this is what to ask NetworkManager.
    Apply(Command),
}

pub struct Editor {
    pub target: Target,
    pub method: Method,
    pub addresses: String,
    pub gateway: String,
    pub dns: String,
    pub routes: String,
    pub ignore_auto_dns: bool,
    pub never_default: bool,
    pub focus: Field,
    pub issue: Option<Issue>,
    /// The settings that passed the checks and wait for a yes.
    pub confirming: Option<Ipv4Settings>,
}

impl Editor {
    pub fn new(target: Target, settings: &Ipv4Settings) -> Self {
        Self {
            target,
            method: settings.method,
            addresses: format_addresses(&settings.addresses),
            gateway: settings.gateway.map(|g| g.to_string()).unwrap_or_default(),
            dns: format_ips(&settings.dns),
            routes: format_routes(&settings.routes),
            ignore_auto_dns: settings.ignore_auto_dns,
            never_default: settings.never_default,
            focus: Field::Method,
            issue: None,
            confirming: None,
        }
    }

    /// The text of a field, for the ones that are typed.
    pub fn text(&self, field: Field) -> Option<&str> {
        match field {
            Field::Addresses => Some(&self.addresses),
            Field::Gateway => Some(&self.gateway),
            Field::Dns => Some(&self.dns),
            Field::Routes => Some(&self.routes),
            _ => None,
        }
    }

    fn text_mut(&mut self) -> Option<&mut String> {
        match self.focus {
            Field::Addresses => Some(&mut self.addresses),
            Field::Gateway => Some(&mut self.gateway),
            Field::Dns => Some(&mut self.dns),
            Field::Routes => Some(&mut self.routes),
            _ => None,
        }
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Outcome {
        if self.confirming.is_some() {
            return self.answer(code);
        }
        match code {
            KeyCode::Esc => return Outcome::Cancelled,
            KeyCode::Enter => self.review(),
            KeyCode::Tab | KeyCode::Down => self.move_focus(1),
            KeyCode::BackTab | KeyCode::Up => self.move_focus(-1),
            other => self.edit(other),
        }
        Outcome::Open
    }

    fn answer(&mut self, code: KeyCode) -> Outcome {
        let settings = self.confirming.take();
        match (code, settings) {
            (KeyCode::Char('y'), Some(ipv4)) => Outcome::Apply(Command::Save {
                interface: self.target.interface.clone(),
                profile: self.target.profile.clone(),
                ipv4,
            }),
            _ => Outcome::Open,
        }
    }

    fn move_focus(&mut self, delta: isize) {
        let at = FIELDS.iter().position(|f| *f == self.focus).unwrap_or(0);
        let to = at.saturating_add_signed(delta).min(FIELDS.len() - 1);
        self.focus = FIELDS[to];
    }

    fn edit(&mut self, code: KeyCode) {
        self.issue = None;
        match (self.focus, code) {
            (Field::Method, KeyCode::Left) => self.cycle(-1),
            (Field::Method, KeyCode::Right | KeyCode::Char(' ')) => self.cycle(1),
            (Field::IgnoreAutoDns, KeyCode::Char(' ')) => self.ignore_auto_dns ^= true,
            (Field::NeverDefault, KeyCode::Char(' ')) => self.never_default ^= true,
            (_, KeyCode::Char(c)) if c.is_ascii_graphic() || c == ' ' => {
                if let Some(text) = self.text_mut()
                    && text.len() < MAX_TEXT
                {
                    text.push(c);
                }
            }
            (_, KeyCode::Backspace) => {
                if let Some(text) = self.text_mut() {
                    text.pop();
                }
            }
            _ => {}
        }
    }

    fn cycle(&mut self, delta: isize) {
        let at = METHODS.iter().position(|m| *m == self.method).unwrap_or(0);
        let next = at.wrapping_add_signed(delta) % METHODS.len();
        self.method = METHODS[next];
    }

    /// Checks what was typed and, if it is acceptable, asks for a yes.
    fn review(&mut self) {
        match self.build() {
            Ok(settings) => {
                self.issue = None;
                self.confirming = Some(settings);
            }
            Err(issue) => self.issue = Some(issue),
        }
    }

    /// The settings the form stands for, checked.
    pub fn build(&self) -> Result<Ipv4Settings, Issue> {
        let gateway = match self.gateway.trim() {
            "" => None,
            text => Some(in_field(Field::Gateway, netconf::parse_ip(text))?),
        };
        let settings = Ipv4Settings {
            method: self.method,
            addresses: in_field(Field::Addresses, netconf::parse_addresses(&self.addresses))?,
            gateway,
            dns: in_field(Field::Dns, netconf::parse_ips(&self.dns))?,
            ignore_auto_dns: self.ignore_auto_dns,
            routes: in_field(Field::Routes, netconf::parse_routes(&self.routes))?,
            never_default: self.never_default,
        };
        netconf::validate(&settings).map_err(Issue::Config)?;
        Ok(settings)
    }
}

/// A reading of what was typed in a field, with the field named if it failed.
fn in_field<T>(field: Field, result: Result<T, ParseError>) -> Result<T, Issue> {
    result.map_err(|error| Issue::Parse(field, error))
}

#[cfg(test)]
mod tests;
