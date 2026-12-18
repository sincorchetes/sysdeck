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
    change::PrinterPin,
    discovery::{self, Discovery, Entry, Found},
    draw,
    job::{JOBS_EVERY, PRINTERS_EVERY, poll},
    notice::{Notice, acted, changed, failed, printed},
    work::{Pin, Reply, Request},
};

mod actions;

/// Rows a page key moves.
const PAGE: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Printers,
    Jobs,
    /// What was discovered and is not a queue yet.
    Found,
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
    /// Where printers are looked for (USB, network); without it nothing is looked for.
    pub(crate) discovery: Option<Arc<dyn Discovery>>,
    /// `None` until the first look.
    pub(crate) found: Option<Found>,
    pub(crate) found_cursor: usize,
    pub(crate) found_scroll: Scroll,
    pub(crate) confirm: Option<Confirm>,
    /// A removal that waits for `y`: the printer as it was read when the user was asked.
    pub(crate) removal: Option<PrinterPin>,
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
            discovery: None,
            found: None,
            found_cursor: 0,
            found_scroll: Scroll::default(),
            confirm: None,
            removal: None,
            notice: None,
            clock,
        }
    }

    pub fn with_discovery(mut self, discovery: Arc<dyn Discovery>) -> Self {
        self.discovery = Some(discovery);
        self
    }

    /// What was found and is not in the list of printers yet.
    pub(crate) fn discovered(&self) -> Vec<Entry<'_>> {
        self.found
            .as_ref()
            .map_or_else(Vec::new, |found| found.entries(self.printer_list()))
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
    /// "CUPS is not there" before anything else.
    pub(crate) fn problem(&self) -> Option<Failure> {
        let failures = [
            self.printers.as_ref().and_then(|read| read.as_ref().err()),
            self.jobs.as_ref().and_then(|read| read.as_ref().err()),
        ];
        let failures = failures.into_iter().flatten().copied();
        failures
            .clone()
            .find(|failure| failure.is_unreachable())
            .or_else(|| failures.into_iter().next())
    }

    fn len(&self) -> usize {
        match self.section {
            Section::Printers => self.printer_list().len(),
            Section::Jobs => self.job_list().len(),
            Section::Found => self.discovered().len(),
        }
    }

    fn cursor(&mut self) -> &mut usize {
        match self.section {
            Section::Printers => &mut self.printer_cursor,
            Section::Jobs => &mut self.job_cursor,
            Section::Found => &mut self.found_cursor,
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
        self.found_cursor = self
            .found_cursor
            .min(self.discovered().len().saturating_sub(1));
    }

    fn selected_job(&self) -> Option<&QueuedJob> {
        match self.section {
            Section::Jobs => self.job_list().get(self.job_cursor),
            Section::Printers | Section::Found => None,
        }
    }

    /// `Tab`: the queue (where the panel opens), the printers, what was found, and round again.
    fn next_section(&self) -> Section {
        match self.section {
            Section::Jobs => Section::Printers,
            Section::Printers => Section::Found,
            Section::Found => Section::Jobs,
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
                Shortcut::new("d", t!("key_default")),
                Shortcut::new("e", t!("key_pause")),
                Shortcut::new("a", t!("key_accept")),
                Shortcut::new("x", t!("key_remove")),
                Shortcut::new("r", t!("key_refresh")),
            ],
        )]
    }

    fn on_open(&mut self) -> Vec<Job> {
        let mut jobs: Vec<Job> = [
            (Request::Printers, PRINTERS_EVERY),
            (Request::Jobs, JOBS_EVERY),
        ]
        .into_iter()
        .map(|(request, every)| poll(Arc::clone(&self.backend), request, every))
        .collect();
        jobs.extend(self.discovery.iter().map(discovery::poll));
        jobs
    }

    /// While a cancel waits for its answer, every key is the answer: `q` and `Esc` too.
    fn captures_text(&self) -> bool {
        self.confirm.is_some() || self.removal.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        self.notice = None;
        if self.confirm.is_some() {
            return self.answer_confirmation(code);
        }
        if self.removal.is_some() {
            return self.answer_removal(code);
        }
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(PAGE as isize),
            KeyCode::PageUp => self.step(-(PAGE as isize)),
            KeyCode::Home => *self.cursor() = 0,
            KeyCode::End => *self.cursor() = self.len().saturating_sub(1),
            KeyCode::Tab => self.section = self.next_section(),
            KeyCode::Char('r') => return self.refresh(),
            KeyCode::Char('c') => return self.on_job(Action::Cancel),
            KeyCode::Char('p') => return self.on_job(Action::Hold),
            KeyCode::Char('u') => return self.on_job(Action::Release),
            KeyCode::Char('t') => return self.test_page(),
            KeyCode::Char(key @ ('d' | 'e' | 'a' | 'x')) => return self.on_printer(key),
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
            Reply::Found(found) => self.found = Some(found),
            Reply::Acted(action, outcome, read) => {
                self.notice = Some(acted(action, outcome));
                self.jobs = Some(read);
            }
            Reply::Printed(printer, result) => {
                self.notice = Some(printed(&printer, result));
            }
            Reply::Changed(change, outcome, read) => {
                self.notice = Some(changed(change, outcome));
                self.printers = Some(read);
            }
            Reply::Prepared(Ok(pin)) => self.removal = Some(pin),
            Reply::Prepared(Err(failure)) => self.notice = Some(failed(failure)),
        }
        self.clamp_cursors();
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}

#[cfg(test)]
mod change_tests;
#[cfg(test)]
mod test_page_tests;
#[cfg(test)]
mod tests;
