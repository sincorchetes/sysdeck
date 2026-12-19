//! The state and the keys of the panel. Drawing is in [`crate::draw`].

use std::{borrow::Cow, sync::Arc};

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_ipp::Job as QueuedJob;
use sysdeck_panel::{Focus, Job, PanelView, Scroll, Shortcut, ShortcutGroup};

use crate::{
    ID,
    add::Form,
    backend::{Action, Failure, PrintBackend, Printers},
    change::PrinterPin,
    discovery::{self, Discovery, Entry, Found},
    draw,
    job::{JOBS_EVERY, PRINTERS_EVERY, follow, poll},
    notice::{Notice, acted, changed, failed, printed},
    work::{Pin, Reply, Request},
};

mod actions;
mod cursors;
mod dialog;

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
    /// The form to add a printer, while it is open.
    pub(crate) dialog: Option<Form>,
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
            dialog: None,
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
        // A queue that its service does not tell is said in the queue; the printers are still there.
        let failures = failures
            .into_iter()
            .flatten()
            .copied()
            .filter(|failure| *failure != Failure::ServiceMissing);
        failures
            .clone()
            .find(|failure| failure.is_unreachable())
            .or_else(|| failures.into_iter().next())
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
                Shortcut::new("n", t!("key_add")),
                Shortcut::new("d", t!("key_default")),
                Shortcut::new("e", t!("key_pause")),
                Shortcut::new("a", t!("key_accept")),
                Shortcut::new("x", t!("key_remove")),
                Shortcut::new("r", t!("key_refresh")),
            ],
        )]
    }

    fn on_open(&mut self) -> Vec<Job> {
        // The printers and the queue come by the signals of the service when there is one, by
        // the clock otherwise.
        let mut jobs = if self.backend.follows_service() {
            vec![follow(Arc::clone(&self.backend))]
        } else {
            vec![
                poll(Arc::clone(&self.backend), Request::Printers, PRINTERS_EVERY),
                poll(Arc::clone(&self.backend), Request::Jobs, JOBS_EVERY),
            ]
        };
        jobs.extend(self.discovery.iter().map(discovery::poll));
        jobs
    }

    /// While a cancel waits for its answer, every key is the answer: `q` and `Esc` too.
    fn captures_text(&self) -> bool {
        self.confirm.is_some() || self.removal.is_some() || self.dialog.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        self.notice = None;
        if self.dialog.is_some() {
            return self.on_dialog_key(code);
        }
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
            KeyCode::Char('n') => return self.open_form(),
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
            Reply::Ppds(read) => self.drivers_arrive(read),
            Reply::Added(outcome, read) => {
                self.add_ends(outcome);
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
mod dialog_tests;
#[cfg(test)]
mod open_tests;
#[cfg(test)]
mod test_page_tests;
#[cfg(test)]
mod tests;
