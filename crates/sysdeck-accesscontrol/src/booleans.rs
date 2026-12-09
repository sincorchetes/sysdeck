//! The booleans of the SELinux policy: the list, its filter and its keys.

use crossterm::event::KeyCode;
use sysdeck_core::security::mac::Boolean;
use sysdeck_panel::{LineForm, LineOutcome, Scroll};

use crate::panel::{AccessControlPanel, PAGE, Pending};

/// What the booleans view holds.
#[derive(Default)]
pub struct BooleansView {
    pub cursor: usize,
    pub scroll: Scroll,
    /// Only the booleans whose name has this text.
    pub filter: String,
    /// The box that asks for the filter, while it is open.
    pub form: Option<LineForm>,
}

impl AccessControlPanel {
    /// The booleans that pass the filter.
    pub(crate) fn booleans_shown(&self) -> Vec<&Boolean> {
        let Some(seen) = &self.seen else {
            return vec![];
        };
        let wanted = self.booleans.filter.to_lowercase();
        seen.booleans
            .iter()
            .filter(|b| wanted.is_empty() || b.name.to_lowercase().contains(&wanted))
            .collect()
    }

    pub(crate) fn boolean_step(&mut self, by: isize) {
        let last = self.booleans_shown().len().saturating_sub(1);
        let view = &mut self.booleans;
        view.cursor = view.cursor.saturating_add_signed(by).min(last);
    }

    /// `t` or `Enter`: asks whether to turn the boolean under the cursor the other way. One that
    /// has a change waiting is left alone, as committing would apply that too.
    fn ask_boolean(&mut self) {
        self.notice = None;
        let Some(boolean) = self.booleans_shown().get(self.booleans.cursor).copied() else {
            return;
        };
        if boolean.on != boolean.pending {
            return;
        }
        self.pending = Some(Pending::Boolean {
            name: boolean.name.clone(),
            value: !boolean.on,
            seen: boolean.on,
        });
    }

    /// The keys of the booleans view while the filter box is closed.
    pub(super) fn booleans_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.boolean_step(1),
            KeyCode::Up | KeyCode::Char('k') => self.boolean_step(-1),
            KeyCode::PageDown => self.boolean_step(PAGE),
            KeyCode::PageUp => self.boolean_step(-PAGE),
            KeyCode::Home => self.boolean_step(isize::MIN / 2),
            KeyCode::End => self.boolean_step(isize::MAX / 2),
            KeyCode::Char('t') | KeyCode::Enter => self.ask_boolean(),
            KeyCode::Char('/') => {
                let form = LineForm::new(
                    rust_i18n::t!("filter_title"),
                    rust_i18n::t!("filter_question"),
                );
                self.booleans.form = Some(form.prefilled(&self.booleans.filter));
            }
            _ => {}
        }
    }

    /// A key typed into the filter box.
    pub(super) fn type_filter(&mut self, code: KeyCode) {
        let Some(form) = self.booleans.form.as_mut() else {
            return;
        };
        match form.handle_key(code) {
            LineOutcome::Open => {}
            LineOutcome::Cancelled => self.booleans.form = None,
            LineOutcome::Submit(text) => {
                self.booleans.form = None;
                self.booleans.filter = text.trim().to_owned();
                self.booleans.cursor = 0;
                self.booleans.scroll.reset();
            }
        }
    }
}
