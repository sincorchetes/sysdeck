//! The keys of the list of entries.

use crossterm::event::KeyCode;
use sysdeck_panel::PAGE;

use super::LogsPanel;
use crate::{job::Request, model::Boot, range::Range};

impl LogsPanel {
    pub(super) fn list_key(&mut self, code: KeyCode) {
        self.notice = None;
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(isize::try_from(PAGE).unwrap_or(10)),
            KeyCode::PageUp => self.step(-isize::try_from(PAGE).unwrap_or(10)),
            KeyCode::Home | KeyCode::Char('g') => {
                self.selected = 0;
                self.ask_older();
            }
            KeyCode::End | KeyCode::Char('G') => {
                self.selected = self.entries.len().saturating_sub(1)
            }
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') => {
                self.detail = self.entries.get(self.selected).cloned();
            }
            KeyCode::Char('p') => {
                self.filter.level = self.filter.level.next();
                self.reload();
            }
            KeyCode::Char('b') => {
                self.filter.boot = match self.filter.boot {
                    Boot::Current => Boot::All,
                    Boot::All => Boot::Current,
                };
                self.reload();
            }
            KeyCode::Char('s') => {
                // Chosen dates give way to "how far back" again.
                if self.filter.range.is_open() {
                    self.filter.window = self.filter.window.next();
                }
                self.filter.range = Range::default();
                self.reload();
            }
            KeyCode::Char('u') => self.open_units(),
            KeyCode::Char('/') => self.open_search(),
            KeyCode::Char('d') => self.open_range(),
            KeyCode::Char('e') => self.open_export(),
            KeyCode::Char('f') => self.set_follow(!self.follow),
            KeyCode::Char('r') => self.reload(),
            _ => {}
        }
        // Moving up while following stops following: the user is reading, not watching.
        if self.follow
            && self.selected + 1 < self.entries.len()
            && matches!(
                code,
                KeyCode::Up
                    | KeyCode::Char('k')
                    | KeyCode::PageUp
                    | KeyCode::Home
                    | KeyCode::Char('g')
            )
        {
            self.follow = false;
            let _ = self.requests.try_send(Request::Follow(false));
        }
    }
}
