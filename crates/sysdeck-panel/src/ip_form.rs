//! The form where the IP settings of an interface are edited, for IPv4 and IPv6: what is
//! typed, which field has the focus, and what each key does. Drawing is in
//! [`crate::ip_form_draw`].

use std::net::{Ipv4Addr, Ipv6Addr};

use crossterm::event::KeyCode;
use sysdeck_core::netconf::{ConfigError, IpConfig, ParseError};

mod page;

pub(crate) use page::MAX_TEXT;
use page::{Page, PageIssue};

/// Which family a page is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Proto {
    V4,
    V6,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Field {
    Protocol,
    Method,
    Addresses,
    Gateway,
    Dns,
    IgnoreAutoDns,
    Routes,
    NeverDefault,
}

pub(crate) const FIELDS: [Field; 8] = [
    Field::Protocol,
    Field::Method,
    Field::Addresses,
    Field::Gateway,
    Field::Dns,
    Field::IgnoreAutoDns,
    Field::Routes,
    Field::NeverDefault,
];

/// Why what was typed cannot be applied, and in which family.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Issue {
    Parse(Proto, Field, ParseError),
    Config(Proto, ConfigError),
}

impl Issue {
    pub(crate) fn proto(&self) -> Proto {
        match self {
            Self::Parse(proto, ..) | Self::Config(proto, _) => *proto,
        }
    }
}

/// What a key did to the form.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Still on screen.
    Open,
    Cancelled,
    /// Confirmed: these are the settings to save.
    Apply(IpConfig),
}

pub struct IpForm {
    /// What is being edited (an interface), for the title and the question.
    pub(crate) name: String,
    v4: Page,
    v6: Page,
    /// The page on screen.
    pub(crate) proto: Proto,
    pub(crate) focus: Field,
    pub(crate) issue: Option<Issue>,
    /// The settings that passed the checks and wait for a yes.
    pub(crate) confirming: Option<IpConfig>,
}

impl IpForm {
    /// A form for what is called `name`, filled in with `config`.
    pub fn new(name: impl Into<String>, config: &IpConfig) -> Self {
        Self {
            name: name.into(),
            v4: Page::new(&config.v4),
            v6: Page::new(&config.v6),
            proto: Proto::V4,
            focus: Field::Protocol,
            issue: None,
            confirming: None,
        }
    }

    /// The page on screen.
    pub(crate) fn page(&self) -> &Page {
        match self.proto {
            Proto::V4 => &self.v4,
            Proto::V6 => &self.v6,
        }
    }

    fn page_mut(&mut self) -> &mut Page {
        match self.proto {
            Proto::V4 => &mut self.v4,
            Proto::V6 => &mut self.v6,
        }
    }

    /// Draws the form, in a box in the middle of `area`.
    pub fn draw(&self, frame: &mut ratatui::Frame, area: ratatui::layout::Rect) {
        crate::ip_form_draw::draw(self, frame, area);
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
        match (code, self.confirming.take()) {
            (KeyCode::Char('y'), Some(config)) => Outcome::Apply(config),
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
        let focus = self.focus;
        match (focus, code) {
            (Field::Protocol, KeyCode::Left | KeyCode::Right | KeyCode::Char(' ')) => {
                self.proto = match self.proto {
                    Proto::V4 => Proto::V6,
                    Proto::V6 => Proto::V4,
                };
            }
            (Field::Method, KeyCode::Left) => self.cycle(-1),
            (Field::Method, KeyCode::Right | KeyCode::Char(' ')) => self.cycle(1),
            (_, KeyCode::Char(' ')) if self.page_mut().flip(focus) => {}
            (_, KeyCode::Char(c)) if c.is_ascii_graphic() || c == ' ' => {
                if let Some(text) = self.page_mut().text_mut(focus)
                    && text.len() < MAX_TEXT
                {
                    text.push(c);
                }
            }
            (_, KeyCode::Backspace) => {
                if let Some(text) = self.page_mut().text_mut(focus) {
                    text.pop();
                }
            }
            _ => {}
        }
    }

    fn cycle(&mut self, delta: isize) {
        match self.proto {
            Proto::V4 => self.v4.cycle::<Ipv4Addr>(delta),
            Proto::V6 => self.v6.cycle::<Ipv6Addr>(delta),
        }
    }

    /// Checks what was typed and, if it is acceptable, asks for a yes. A mistake in the
    /// page that is not on screen brings that page up, so it is seen.
    fn review(&mut self) {
        match self.build() {
            Ok(config) => {
                self.issue = None;
                self.confirming = Some(config);
            }
            Err(issue) => {
                self.proto = issue.proto();
                self.issue = Some(issue);
            }
        }
    }

    /// The settings the form stands for, checked.
    pub(crate) fn build(&self) -> Result<IpConfig, Issue> {
        let v4 = self.v4.build().map_err(|e| issue(Proto::V4, e))?;
        let v6 = self.v6.build().map_err(|e| issue(Proto::V6, e))?;
        Ok(IpConfig { v4, v6 })
    }
}

fn issue(proto: Proto, error: PageIssue) -> Issue {
    match error {
        PageIssue::Parse(field, error) => Issue::Parse(proto, field, error),
        PageIssue::Config(error) => Issue::Config(proto, error),
    }
}

#[cfg(test)]
mod issue_tests;
#[cfg(test)]
mod tests;
