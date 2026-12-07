//! The rows of the list and the cursor on them.

use crossterm::event::KeyCode;

use super::UsersPanel;
use crate::model::{Group, Snapshot, User};

const PAGE: isize = 10;

/// What a row is, by number, which is what keeps the cursor on it when the list changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    User(u32),
    Group(u32),
}

/// A row of the list, borrowed from the reading.
#[derive(Debug, Clone, Copy)]
pub enum Row<'a> {
    User(&'a User),
    Group(&'a Group),
}

impl Row<'_> {
    pub fn key(&self) -> Key {
        match self {
            Row::User(u) => Key::User(u.uid),
            Row::Group(g) => Key::Group(g.gid),
        }
    }
}

/// Every row, in the order they are drawn: the people, then the groups.
pub fn rows(snapshot: &Snapshot) -> Vec<Row<'_>> {
    snapshot
        .users
        .iter()
        .map(Row::User)
        .chain(snapshot.groups.iter().map(Row::Group))
        .collect()
}

impl UsersPanel {
    pub(crate) fn rows(&self) -> Vec<Row<'_>> {
        self.snapshot.as_ref().map(rows).unwrap_or_default()
    }

    /// Where the cursor is: the row it is on, or the first if that one is gone.
    pub(crate) fn cursor(&self) -> usize {
        let rows = self.rows();
        self.selected
            .and_then(|key| rows.iter().position(|r| r.key() == key))
            .unwrap_or(0)
    }

    pub(crate) fn current(&self) -> Option<Row<'_>> {
        self.rows().get(self.cursor()).copied()
    }

    /// The user under the cursor, if the cursor is on one.
    pub(crate) fn current_user(&self) -> Option<&User> {
        match self.current()? {
            Row::User(user) => Some(user),
            Row::Group(_) => None,
        }
    }

    /// The group under the cursor, if the cursor is on one.
    pub(crate) fn current_group(&self) -> Option<&Group> {
        match self.current()? {
            Row::Group(group) => Some(group),
            Row::User(_) => None,
        }
    }

    /// Moves the cursor `by` rows, stopping at both ends.
    pub(super) fn step(&mut self, by: isize) {
        let rows = self.rows();
        let Some(last) = rows.len().checked_sub(1) else {
            return;
        };
        let at = self.cursor().saturating_add_signed(by).min(last);
        self.selected = rows.get(at).map(Row::key);
    }

    pub(super) fn press(&mut self, code: KeyCode) {
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(PAGE),
            KeyCode::PageUp => self.step(-PAGE),
            KeyCode::Home => self.step(isize::MIN / 2),
            KeyCode::End => self.step(isize::MAX / 2),
            KeyCode::Char('n') => self.new_user(),
            KeyCode::Char('g') => self.new_group(),
            KeyCode::Char('m') => self.edit_members(),
            KeyCode::Enter if self.current_group().is_some() => self.edit_members(),
            KeyCode::Char('x') => self.ask_delete(false),
            KeyCode::Char('X') => self.ask_delete(true),
            _ => {}
        }
    }
}
