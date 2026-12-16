//! The boxes that ask for a filter or a file, and what is done with the answers.

use std::path::PathBuf;

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_panel::{LineForm, LineOutcome};

use super::{Asking, LogsPanel, State};
use crate::{
    export,
    job::{self, Exported, Request},
    model::{Boot, Filter, Level, Window},
    picker::{Picked, UnitPicker},
    range::Range,
    range_box::{RangeBox, RangeOutcome},
};

impl LogsPanel {
    /// Shows what one unit wrote, all of it from this boot and at every priority, following
    /// what it writes next. For a unit another panel handed over: `None` if the name is not
    /// one a query can take.
    pub(super) fn show_unit(&mut self, unit: &str) -> Option<()> {
        if !unit_name(unit) {
            return None;
        }
        self.asking = None;
        self.detail = None;
        self.filter = Filter {
            level: Level::All,
            unit: Some(unit.to_owned()),
            window: Window::Forever,
            ..Filter::default()
        };
        self.follow = true;
        // A panel that was never opened asks for its entries when it is.
        if self.state != State::Idle {
            self.reload();
        }
        Some(())
    }

    /// Opens the list of units, and asks the job which ones the journal has.
    pub(super) fn open_units(&mut self) {
        self.asking = Some(Asking::Unit(UnitPicker::new(self.filter.unit.clone())));
        if self
            .requests
            .try_send(Request::Units(self.filter.clone()))
            .is_err()
        {
            // Without the list the unit can still be typed.
            self.take_units(vec![]);
        }
    }

    pub(super) fn take_units(&mut self, units: Vec<String>) {
        if let Some(Asking::Unit(picker)) = self.asking.as_mut() {
            picker.fill(units);
        }
    }

    pub(super) fn open_search(&mut self) {
        let text = self.filter.text.clone().unwrap_or_default();
        self.asking = Some(Asking::Text(
            LineForm::new(t!("search_title"), t!("search_question")).prefilled(&text),
        ));
    }

    /// A key while a box is open. An empty answer clears the filter it is for.
    pub(super) fn type_in_box(&mut self, code: KeyCode) {
        match self.asking.as_mut() {
            Some(Asking::Unit(picker)) => match picker.handle_key(code) {
                Picked::Open => {}
                Picked::Cancelled => self.asking = None,
                Picked::Chosen(unit) => {
                    self.asking = None;
                    self.filter.unit = unit.filter(|u| unit_name(u));
                    self.reload();
                }
            },
            Some(Asking::Text(form)) => match form.handle_key(code) {
                LineOutcome::Open => {}
                LineOutcome::Cancelled => self.asking = None,
                LineOutcome::Submit(text) => {
                    self.asking = None;
                    self.filter.text = Some(text).filter(|t| t != "-");
                    self.reload();
                }
            },
            Some(Asking::Range(range)) => match range.handle_key(code) {
                RangeOutcome::Open => {}
                RangeOutcome::Cancelled => self.asking = None,
                RangeOutcome::Chosen(range) => {
                    self.asking = None;
                    self.choose_range(range);
                }
            },
            Some(Asking::Export(form)) => match form.handle_key(code) {
                LineOutcome::Open => {}
                LineOutcome::Cancelled => self.asking = None,
                LineOutcome::Submit(typed) => {
                    self.asking = None;
                    self.export(&typed);
                }
            },
            None => {}
        }
    }

    pub(super) fn open_range(&mut self) {
        let range = RangeBox::new(self.filter.range, job::now());
        self.asking = Some(Asking::Range(range));
    }

    /// Dates may fall in any boot, and what has an end cannot be followed.
    fn choose_range(&mut self, range: Range) {
        self.filter.range = range;
        if !range.is_open() {
            self.filter.boot = Boot::All;
        }
        if range.until.is_some() {
            self.set_follow(false);
        }
        self.reload();
    }

    pub(super) fn open_export(&mut self) {
        let form = LineForm::new(t!("export_title"), t!("export_question"));
        self.asking = Some(Asking::Export(
            form.prefilled(&export::suggested(job::now())),
        ));
    }

    fn export(&mut self, typed: &str) {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let Some(path) = export::resolve(typed, home.as_deref()) else {
            self.notice = Some((t!("export_bad_path").into_owned(), false));
            return;
        };
        let request = Request::Export {
            filter: self.filter.clone(),
            path,
        };
        let said = if self.requests.try_send(request).is_ok() {
            (t!("exporting").into_owned(), true)
        } else {
            (t!("busy").into_owned(), false)
        };
        self.notice = Some(said);
    }

    pub(super) fn take_exported(&mut self, result: Result<Exported, String>) {
        self.notice = Some(match result {
            Ok(done) => {
                let key = if done.cut { "exported_cut" } else { "exported" };
                (
                    t!(key, lines = done.lines, path = done.path).into_owned(),
                    true,
                )
            }
            Err(reason) => (t!("export_failed", error = reason).into_owned(), false),
        });
    }
}

/// A unit name is plain characters: it is only ever put in a query, but it is checked anyway.
pub(crate) fn unit_name(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 128
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '@' | ':' | '\\'))
}
