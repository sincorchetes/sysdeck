//! The form where a bond is made: its name, its mode and the interfaces that go in it.
//! Drawing is in [`crate::bond_form_draw`].

use crossterm::event::KeyCode;

use crate::{
    bond::{self, DEFAULT_MODE, MAX_NAME, MODES, Refusal},
    model::Member,
    nm::Command,
};

/// What a key did to the form.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Still on screen.
    Open,
    Cancelled,
    /// Confirmed: this is what to ask NetworkManager.
    Create(Command),
}

/// A line of the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Row {
    Name,
    Mode,
    Member(usize),
}

pub struct BondForm {
    pub(crate) name: String,
    mode: usize,
    /// The interfaces that can go in, and whether each is chosen.
    pub(crate) members: Vec<(Member, bool)>,
    /// Names in use, which the new one cannot be.
    taken: Vec<String>,
    pub(crate) focus: Row,
    pub(crate) refusal: Option<Refusal>,
    /// The bond passed the checks and waits for a yes.
    pub(crate) confirming: bool,
}

impl BondForm {
    /// A form to make a bond out of `candidates`; `taken` are the names already in use.
    pub fn new(candidates: Vec<Member>, taken: Vec<String>) -> Self {
        let name = (0..100)
            .map(|n| format!("bond{n}"))
            .find(|name| !taken.contains(name))
            .unwrap_or_default();
        let mode = MODES.iter().position(|m| *m == DEFAULT_MODE).unwrap_or(0);
        Self {
            name,
            mode,
            members: candidates
                .into_iter()
                .map(|member| (member, false))
                .collect(),
            taken,
            focus: Row::Name,
            refusal: None,
            confirming: false,
        }
    }

    /// The mode chosen.
    pub(crate) fn mode(&self) -> &'static str {
        MODES[self.mode]
    }

    pub(crate) fn rows(&self) -> Vec<Row> {
        let members = (0..self.members.len()).map(Row::Member);
        [Row::Name, Row::Mode].into_iter().chain(members).collect()
    }

    fn chosen(&self) -> Vec<Member> {
        self.members
            .iter()
            .filter(|(_, on)| *on)
            .map(|(member, _)| member.clone())
            .collect()
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Outcome {
        if self.confirming {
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
        self.confirming = false;
        if code != KeyCode::Char('y') {
            return Outcome::Open;
        }
        Outcome::Create(Command::CreateBond {
            name: self.name.clone(),
            mode: self.mode().to_owned(),
            members: self.chosen(),
        })
    }

    fn move_focus(&mut self, delta: isize) {
        let rows = self.rows();
        let at = rows.iter().position(|r| *r == self.focus).unwrap_or(0);
        self.focus = rows[at.saturating_add_signed(delta).min(rows.len() - 1)];
    }

    fn edit(&mut self, code: KeyCode) {
        self.refusal = None;
        match (self.focus, code) {
            (Row::Mode, KeyCode::Left) => self.cycle(-1),
            (Row::Mode, KeyCode::Right | KeyCode::Char(' ')) => self.cycle(1),
            (Row::Member(at), KeyCode::Char(' ')) => self.members[at].1 ^= true,
            (Row::Name, KeyCode::Char(c)) if c.is_ascii_graphic() && self.name.len() < MAX_NAME => {
                self.name.push(c);
            }
            (Row::Name, KeyCode::Backspace) => {
                self.name.pop();
            }
            _ => {}
        }
    }

    fn cycle(&mut self, delta: isize) {
        let len = MODES.len();
        self.mode = (self.mode + len).saturating_add_signed(delta) % len;
    }

    /// Checks the bond and, if it is acceptable, asks for a yes.
    fn review(&mut self) {
        let result = bond::check(&self.name, self.mode(), self.chosen().len(), &self.taken);
        match result {
            Ok(()) => {
                self.refusal = None;
                self.confirming = true;
            }
            Err(refusal) => self.refusal = Some(refusal),
        }
    }
}

#[cfg(test)]
mod tests;
