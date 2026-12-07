//! Navigable rows of USB and Thunderbolt devices and top-level key dispatch.

use crossterm::event::KeyCode;

use super::UsbPanel;
use crate::model::{BoltDevice, BoltState, GuardTarget, Snapshot, UsbDevice};

const PAGE: isize = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Key {
    Usb(String),
    Bolt(String),
}

#[derive(Debug, Clone, Copy)]
pub enum Row<'a> {
    Usb(&'a UsbDevice),
    Bolt(&'a BoltDevice),
}

impl Row<'_> {
    pub fn key(&self) -> Key {
        match self {
            Row::Usb(d) => Key::Usb(d.port.clone()),
            Row::Bolt(b) => Key::Bolt(b.uid.clone()),
        }
    }
}

pub fn rows(snapshot: &Snapshot) -> Vec<Row<'_>> {
    let bolt_iter = match &snapshot.bolt {
        BoltState::Absent => [].iter(),
        BoltState::Active { devices, .. } => devices.iter(),
    };
    snapshot
        .usb
        .iter()
        .map(Row::Usb)
        .chain(bolt_iter.map(Row::Bolt))
        .collect()
}

impl UsbPanel {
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
            KeyCode::Char('g') => self.unlock_guard(),
            KeyCode::Char('a') | KeyCode::Enter => self.allow_or_authorize(),
            KeyCode::Char('b') => self.usb_quick_policy(GuardTarget::Block),
            KeyCode::Char('R') => self.usb_quick_policy(GuardTarget::Reject),
            KeyCode::Char('P') => self.open_policy_form(),
            KeyCode::Char('e') => self.bolt_enroll(),
            KeyCode::Char('x') => self.bolt_forget(),
            _ => {}
        }
    }
}
