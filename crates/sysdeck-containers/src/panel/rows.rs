//! Navigable rows of containers and local images and top-level key dispatch.

use crossterm::event::KeyCode;

use super::ContainersPanel;
use crate::{
    job::Request,
    model::{Container, Image, Snapshot},
};

const PAGE: isize = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Key {
    Container(String),
    Image(String),
}

#[derive(Debug, Clone, Copy)]
pub enum Row<'a> {
    Container(&'a Container),
    Image(&'a Image),
}

impl Row<'_> {
    pub fn key(&self) -> Key {
        match self {
            Row::Container(c) => Key::Container(c.id.clone()),
            Row::Image(i) => Key::Image(i.id.clone()),
        }
    }
}

pub fn rows(snapshot: &Snapshot) -> Vec<Row<'_>> {
    snapshot
        .containers
        .iter()
        .map(Row::Container)
        .chain(snapshot.images.iter().map(Row::Image))
        .collect()
}

impl ContainersPanel {
    pub(crate) fn rows(&self) -> Vec<Row<'_>> {
        self.snapshot.as_ref().map(rows).unwrap_or_default()
    }

    pub(crate) fn cursor(&self) -> usize {
        let rows = self.rows();
        self.selected
            .as_ref()
            .and_then(|key| rows.iter().position(|r| &r.key() == key))
            .unwrap_or(0)
    }

    pub(crate) fn current(&self) -> Option<Row<'_>> {
        self.rows().get(self.cursor()).copied()
    }

    pub(crate) fn current_container(&self) -> Option<&Container> {
        let snap = self.snapshot.as_ref()?;
        match self.current()? {
            Row::Container(c) => snap.container(&c.id),
            Row::Image(_) => None,
        }
    }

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
            KeyCode::Char('r') => {
                self.send(Request::Refresh, None);
            }
            KeyCode::Char('E') => self.switch_engine(),
            KeyCode::Char('s') => self.ask_start(),
            KeyCode::Char('t') => self.ask_stop(),
            KeyCode::Char('R') => self.ask_restart(),
            KeyCode::Char('p') => self.ask_pause_toggle(),
            KeyCode::Char('l') | KeyCode::Enter => self.open_logs(),
            KeyCode::Char('o') => self.ask_shell(),
            KeyCode::Char('x') => self.ask_remove(),
            _ => {}
        }
    }
}
