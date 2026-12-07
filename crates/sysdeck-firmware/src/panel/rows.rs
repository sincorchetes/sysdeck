//! Navigable rows of firmware devices and LVFS remotes and top-level key dispatch.

use crossterm::event::KeyCode;

use super::FirmwarePanel;
use crate::model::{FirmwareDevice, Remote, Snapshot};

const PAGE: isize = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Key {
    Device(String),
    Remote(String),
}

#[derive(Debug, Clone, Copy)]
pub enum Row<'a> {
    Device(&'a FirmwareDevice),
    Remote(&'a Remote),
}

impl Row<'_> {
    pub fn key(&self) -> Key {
        match self {
            Row::Device(d) => Key::Device(d.device_id.clone()),
            Row::Remote(r) => Key::Remote(r.id.clone()),
        }
    }
}

pub fn rows(snapshot: &Snapshot) -> Vec<Row<'_>> {
    snapshot
        .devices
        .iter()
        .map(Row::Device)
        .chain(snapshot.remotes.iter().map(Row::Remote))
        .collect()
}

impl FirmwarePanel {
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

    pub(crate) fn current_device(&self) -> Option<&FirmwareDevice> {
        let snap = self.snapshot.as_ref()?;
        match self.current()? {
            Row::Device(d) => snap.device(&d.device_id),
            Row::Remote(_) => None,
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
            KeyCode::Char('r') => self.refresh_metadata(),
            KeyCode::Char('U') | KeyCode::Enter => self.ask_upgrade(),
            KeyCode::Char('f') => self.open_local_cab(),
            KeyCode::Char('a') => self.ask_activate(),
            KeyCode::Char('u') => self.ask_unlock(),
            KeyCode::Char('v') => self.verify_device(),
            KeyCode::Char('c') => self.clear_error(),
            _ => {}
        }
    }
}
