//! The keys of the form to add a printer, and what its answers do to it.

use std::sync::Arc;

use crossterm::event::KeyCode;
use sysdeck_ipp::{Ppd, PpdQuery};
use sysdeck_panel::Job;

use super::{PrintingPanel, Section};
use crate::{
    add::{Field, Form},
    backend::Failure,
    discovery::Entry,
    job::ask,
    notice::{add_unavailable, added, failed, no_driver},
    work::{Outcome, Request},
};

impl PrintingPanel {
    /// `n`: the form for the printer chosen among those that were found, or an empty one.
    pub(super) fn open_form(&mut self) -> Vec<Job> {
        let form = match self.section {
            Section::Found => match self.discovered().get(self.found_cursor) {
                Some(Entry::Usb(usb)) => Form::from_usb(usb),
                Some(Entry::Network(network)) => Form::from_network(network),
                None => None,
            },
            _ => Some(Form::manual()),
        };
        let Some(form) = form else {
            self.notice = Some(add_unavailable());
            return vec![];
        };
        let matching = form.device_id.clone().map(|id| PpdQuery {
            make: None,
            device_id: Some(id),
        });
        self.dialog = Some(form);
        matching
            .map(|query| vec![ask(Arc::clone(&self.backend), Request::Ppds(query))])
            .unwrap_or_default()
    }

    pub(super) fn on_dialog_key(&mut self, code: KeyCode) -> Vec<Job> {
        let Some(form) = self.dialog.as_mut() else {
            return vec![];
        };
        if let Some(printer) = form.staged.take() {
            return match code {
                KeyCode::Char('y') => vec![ask(Arc::clone(&self.backend), Request::Add(printer))],
                _ => vec![],
            };
        }
        match code {
            KeyCode::Esc => self.dialog = None,
            KeyCode::Tab | KeyCode::Down => form.next(),
            KeyCode::BackTab | KeyCode::Up => form.previous(),
            KeyCode::Left => form.choose(-1),
            KeyCode::Right => form.choose(1),
            KeyCode::Backspace => form.backspace(),
            KeyCode::Char(c) => form.type_char(c),
            KeyCode::Enter if form.focus == Field::Search => return self.search_drivers(),
            KeyCode::Enter => {
                let _ = form.stage();
            }
            _ => {}
        }
        vec![]
    }

    /// Enter on the search row: the installed PPDs of that make.
    pub(super) fn search_drivers(&self) -> Vec<Job> {
        let Some(form) = self.dialog.as_ref().filter(|form| !form.search.is_empty()) else {
            return vec![];
        };
        let query = PpdQuery {
            make: Some(form.search.clone()),
            device_id: None,
        };
        vec![ask(Arc::clone(&self.backend), Request::Ppds(query))]
    }

    /// The PPDs that were asked for arrive: the form offers them, or says that there are none.
    pub(super) fn drivers_arrive(&mut self, read: Result<Vec<Ppd>, Failure>) {
        let Some(form) = self.dialog.as_mut() else {
            return;
        };
        match read {
            Ok(found) if found.is_empty() => self.notice = Some(no_driver()),
            Ok(found) => form.set_drivers(&found),
            Err(failure) => self.notice = Some(failed(failure)),
        }
    }

    /// The answer to an add: the form closes only when the printer was added.
    pub(super) fn add_ends(&mut self, outcome: Outcome) {
        self.notice = Some(added(outcome));
        if outcome == Outcome::Done {
            self.dialog = None;
        }
    }
}
