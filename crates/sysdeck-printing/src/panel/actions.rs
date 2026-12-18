//! What the keys of the panel do: read again, act on a job, send a test page.

use std::sync::Arc;

use crossterm::event::KeyCode;
use sysdeck_panel::Job;

use super::{Confirm, PrintingPanel, Section};
use crate::{
    backend::Action,
    discovery,
    job::ask,
    notice::{not_accepting, not_possible},
    work::{Pin, Request},
};

impl PrintingPanel {
    pub(super) fn refresh(&self) -> Vec<Job> {
        let mut jobs: Vec<Job> = [Request::Printers, Request::Jobs]
            .into_iter()
            .map(|request| ask(Arc::clone(&self.backend), request))
            .collect();
        jobs.extend(self.discovery.iter().map(discovery::ask));
        jobs
    }

    /// What `c`, `p` and `u` do: ask first for a cancel, act at once for the others.
    pub(super) fn on_job(&mut self, action: Action) -> Vec<Job> {
        let Some(job) = self.selected_job() else {
            return vec![];
        };
        if !action.allowed(job.state) {
            self.notice = Some(not_possible());
            return vec![];
        }
        let pin = Pin::of(job);
        if action == Action::Cancel {
            let name = job.name.as_str().to_owned();
            self.confirm = Some(Confirm { pin, name });
            return vec![];
        }
        vec![self.act(action, pin)]
    }

    /// `t`: a test page for the chosen printer, if it takes jobs.
    pub(super) fn test_page(&mut self) -> Vec<Job> {
        if self.section != Section::Printers {
            return vec![];
        }
        let Some(printer) = self.printer_list().get(self.printer_cursor) else {
            return vec![];
        };
        if !printer.accepting_jobs {
            self.notice = Some(not_accepting());
            return vec![];
        }
        let is_default =
            matches!(&self.printers, Some(Ok(p)) if p.default.as_ref() == Some(&printer.name));
        let request = Request::TestPage {
            printer: printer.clone(),
            is_default,
            when: (self.clock)(),
        };
        vec![ask(Arc::clone(&self.backend), request)]
    }

    pub(super) fn act(&self, action: Action, pin: Pin) -> Job {
        ask(Arc::clone(&self.backend), Request::Act(action, pin))
    }

    pub(super) fn answer_confirmation(&mut self, code: KeyCode) -> Vec<Job> {
        let Some(Confirm { pin, .. }) = self.confirm.take() else {
            return vec![];
        };
        match code {
            KeyCode::Char('y') => vec![self.act(Action::Cancel, pin)],
            _ => vec![],
        }
    }
}
