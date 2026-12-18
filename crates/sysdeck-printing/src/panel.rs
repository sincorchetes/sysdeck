//! The state and the keys of the panel. Drawing is in [`crate::draw`].

use std::{borrow::Cow, sync::Arc};

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_ipp::Job as QueuedJob;
use sysdeck_panel::{Focus, Job, PanelView, Scroll, Shortcut, ShortcutGroup};

use crate::{
    ID,
    backend::{Action, Failure, PrintBackend, Printers},
    draw,
    job::{JOBS_EVERY, PRINTERS_EVERY, ask, poll},
    notice::{Notice, acted, not_accepting, not_possible, printed},
    work::{Pin, Reply, Request},
};

/// Rows a page key moves.
const PAGE: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Printers,
    Jobs,
}

/// A cancel that waits for `y`: the job as the user saw it, and its name for the question.
pub struct Confirm {
    pub pin: Pin,
    pub name: String,
}

pub struct PrintingPanel {
    pub(crate) backend: Arc<dyn PrintBackend>,
    /// `None` until the first answer.
    pub(crate) printers: Option<Result<Printers, Failure>>,
    pub(crate) jobs: Option<Result<Vec<QueuedJob>, Failure>>,
    pub(crate) section: Section,
    pub(crate) printer_cursor: usize,
    pub(crate) job_cursor: usize,
    pub(crate) printer_scroll: Scroll,
    pub(crate) job_scroll: Scroll,
    pub(crate) confirm: Option<Confirm>,
    pub(crate) notice: Option<Notice>,
    /// Seconds since the epoch, to say how long ago a job was made.
    pub(crate) clock: fn() -> i64,
}

impl PrintingPanel {
    pub fn new(backend: Arc<dyn PrintBackend>, clock: fn() -> i64) -> Self {
        Self {
            backend,
            printers: None,
            jobs: None,
            section: Section::Jobs,
            printer_cursor: 0,
            job_cursor: 0,
            printer_scroll: Scroll::default(),
            job_scroll: Scroll::default(),
            confirm: None,
            notice: None,
            clock,
        }
    }

    pub(crate) fn printer_list(&self) -> &[sysdeck_ipp::Printer] {
        match &self.printers {
            Some(Ok(printers)) => &printers.list,
            _ => &[],
        }
    }

    pub(crate) fn job_list(&self) -> &[QueuedJob] {
        match &self.jobs {
            Some(Ok(jobs)) => jobs,
            _ => &[],
        }
    }

    /// Why there is no table to show, if there is none: the first thing that failed, and
    /// "not running" before anything else.
    pub(crate) fn problem(&self) -> Option<Failure> {
        let failures = [
            self.printers.as_ref().and_then(|read| read.as_ref().err()),
            self.jobs.as_ref().and_then(|read| read.as_ref().err()),
        ];
        let failures = failures.into_iter().flatten().copied();
        failures
            .clone()
            .find(|failure| *failure == Failure::NotRunning)
            .or_else(|| failures.into_iter().next())
    }

    fn len(&self) -> usize {
        match self.section {
            Section::Printers => self.printer_list().len(),
            Section::Jobs => self.job_list().len(),
        }
    }

    fn cursor(&mut self) -> &mut usize {
        match self.section {
            Section::Printers => &mut self.printer_cursor,
            Section::Jobs => &mut self.job_cursor,
        }
    }

    fn step(&mut self, delta: isize) {
        let last = self.len().saturating_sub(1);
        let cursor = self.cursor();
        *cursor = cursor.saturating_add_signed(delta).min(last);
    }

    fn clamp_cursors(&mut self) {
        self.printer_cursor = self
            .printer_cursor
            .min(self.printer_list().len().saturating_sub(1));
        self.job_cursor = self.job_cursor.min(self.job_list().len().saturating_sub(1));
    }

    fn selected_job(&self) -> Option<&QueuedJob> {
        match self.section {
            Section::Jobs => self.job_list().get(self.job_cursor),
            Section::Printers => None,
        }
    }

    fn other_section(&self) -> Section {
        match self.section {
            Section::Printers => Section::Jobs,
            Section::Jobs => Section::Printers,
        }
    }

    fn refresh(&self) -> Vec<Job> {
        [Request::Printers, Request::Jobs]
            .into_iter()
            .map(|request| ask(Arc::clone(&self.backend), request))
            .collect()
    }

    /// What `c`, `p` and `u` do: ask first for a cancel, act at once for the others.
    fn on_job(&mut self, action: Action) -> Vec<Job> {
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
    fn test_page(&mut self) -> Vec<Job> {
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

    fn act(&self, action: Action, pin: Pin) -> Job {
        ask(Arc::clone(&self.backend), Request::Act(action, pin))
    }

    fn answer_confirmation(&mut self, code: KeyCode) -> Vec<Job> {
        let Some(Confirm { pin, .. }) = self.confirm.take() else {
            return vec![];
        };
        match code {
            KeyCode::Char('y') => vec![self.act(Action::Cancel, pin)],
            _ => vec![],
        }
    }
}

impl PanelView for PrintingPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f02f}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_printing"),
            vec![
                Shortcut::new("j/k", t!("key_select")),
                Shortcut::new("PgUp/PgDn", t!("key_page")),
                Shortcut::new("Home/End", t!("key_ends")),
                Shortcut::new("Tab", t!("key_section")),
                Shortcut::new("c", t!("key_cancel")),
                Shortcut::new("p", t!("key_hold")),
                Shortcut::new("u", t!("key_release")),
                Shortcut::new("t", t!("key_test_page")),
                Shortcut::new("r", t!("key_refresh")),
            ],
        )]
    }

    fn on_open(&mut self) -> Vec<Job> {
        [
            (Request::Printers, PRINTERS_EVERY),
            (Request::Jobs, JOBS_EVERY),
        ]
        .into_iter()
        .map(|(request, every)| poll(Arc::clone(&self.backend), request, every))
        .collect()
    }

    /// While a cancel waits for its answer, every key is the answer: `q` and `Esc` too.
    fn captures_text(&self) -> bool {
        self.confirm.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        self.notice = None;
        if self.confirm.is_some() {
            return self.answer_confirmation(code);
        }
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(PAGE as isize),
            KeyCode::PageUp => self.step(-(PAGE as isize)),
            KeyCode::Home => *self.cursor() = 0,
            KeyCode::End => *self.cursor() = self.len().saturating_sub(1),
            KeyCode::Tab => self.section = self.other_section(),
            KeyCode::Char('r') => return self.refresh(),
            KeyCode::Char('c') => return self.on_job(Action::Cancel),
            KeyCode::Char('p') => return self.on_job(Action::Hold),
            KeyCode::Char('u') => return self.on_job(Action::Release),
            KeyCode::Char('t') => return self.test_page(),
            _ => {}
        }
        vec![]
    }

    fn apply(&mut self, message: sysdeck_panel::Message) {
        let Ok(reply) = message.downcast::<Reply>() else {
            return;
        };
        match *reply {
            Reply::Printers(read) => self.printers = Some(read),
            Reply::Jobs(read) => self.jobs = Some(read),
            Reply::Acted(action, outcome, read) => {
                self.notice = Some(acted(action, outcome));
                self.jobs = Some(read);
            }
            Reply::Printed(printer, result) => {
                self.notice = Some(printed(&printer, result));
            }
        }
        self.clamp_cursors();
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}

#[cfg(test)]
mod test_page_tests;
#[cfg(test)]
mod tests;
