//! What each key does: moving, typing the filter, opening the picker, choosing.

use crossterm::event::KeyCode;
use sysdeck_panel::{Job, PAGE};

use crate::{
    job::ask,
    panel::MimePanel,
    picker::{Picker, Pressed},
    work::{Change, Op, Request},
};

/// The most characters of a filter.
pub const MOST_FILTER: usize = 64;

impl MimePanel {
    pub(crate) fn key(&mut self, code: KeyCode) -> Vec<Job> {
        if self.picker.is_some() {
            return self.pick(code);
        }
        if self.typing {
            self.type_filter(code);
            return vec![];
        }
        self.list_key(code)
    }

    fn step(&mut self, delta: isize) {
        let last = self.visible.len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(delta).min(last);
    }

    fn list_key(&mut self, code: KeyCode) -> Vec<Job> {
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(PAGE as isize),
            KeyCode::PageUp => self.step(-(PAGE as isize)),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.visible.len().saturating_sub(1),
            KeyCode::Char('/') => {
                self.typing = true;
                self.draft.clone_from(&self.filter);
            }
            KeyCode::Char('r') => return self.reload(),
            KeyCode::Enter => self.open(Op::SetDefault),
            KeyCode::Char('a') => self.open(Op::Add),
            KeyCode::Char('d') => self.open(Op::Remove),
            KeyCode::Char('x') => return self.unset(),
            _ => {}
        }
        vec![]
    }

    fn type_filter(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char(c) if !c.is_control() && self.draft.chars().count() < MOST_FILTER => {
                self.draft.push(c);
            }
            KeyCode::Backspace => {
                self.draft.pop();
            }
            KeyCode::Enter => {
                self.filter.clone_from(&self.draft);
                self.typing = false;
                self.refilter(None);
                self.cursor = 0;
            }
            KeyCode::Esc => {
                self.draft.clear();
                self.filter.clear();
                self.typing = false;
                let name = self.current().map(|row| row.name.clone());
                self.refilter(name);
            }
            _ => {}
        }
    }

    /// Opens the picker for the type under the cursor, or says there is nothing to choose.
    fn open(&mut self, op: Op) {
        let (Some(row), Some(loaded)) = (self.current(), self.loaded()) else {
            return;
        };
        let picker = Picker::new(op, &row.name, &loaded.catalog, &loaded.config);
        if picker.choices.is_empty() {
            self.notice = Some((rust_i18n::t!("no_apps").into_owned(), false));
        } else {
            self.picker = Some(picker);
        }
    }

    fn pick(&mut self, code: KeyCode) -> Vec<Job> {
        let Some(picker) = self.picker.as_mut() else {
            return vec![];
        };
        match picker.press(code) {
            Pressed::Nothing => vec![],
            Pressed::Close => {
                self.picker = None;
                vec![]
            }
            Pressed::Chosen(choice) => {
                let (op, mime) = (picker.op, picker.mime.clone());
                self.picker = None;
                self.write(op, mime, choice.id)
            }
        }
    }

    fn unset(&mut self) -> Vec<Job> {
        let Some(row) = self.current() else {
            return vec![];
        };
        let mime = row.name.clone();
        self.write(Op::UnsetDefault, mime, String::new())
    }

    /// Asks for a change to the user's file, pinned to the file as it is on screen.
    fn write(&self, op: Op, mime: String, id: String) -> Vec<Job> {
        let (Some(dirs), Some(loaded)) = (&self.dirs, self.loaded()) else {
            return vec![];
        };
        let change = Change {
            op,
            mime,
            id,
            loaded: loaded.config.user().clone(),
        };
        vec![ask(dirs.clone(), Request::Write(change))]
    }
}

#[cfg(test)]
mod tests;
