//! The access control panel's state and keys. Drawing is in [`crate::draw`].

use std::{borrow::Cow, sync::Arc};

use crossterm::event::{KeyCode, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_core::security::mac::{Boolean, Status};
use sysdeck_panel::{Focus, Job, PanelView, Scroll, Shortcut, ShortcutGroup};
use tokio::sync::mpsc;

use crate::{
    ID,
    booleans::BooleansView,
    draw,
    event::Event,
    job::{self, Message, Request},
    journal::{Disk, Source, Trouble},
    switch::{Bus, Switch},
};

/// Rows a page key moves.
pub(crate) const PAGE: isize = 10;
/// Requests that can wait for the job.
const QUEUED: usize = 2;

/// What one reading gave.
pub struct Seen {
    pub status: Status,
    pub events: Result<Vec<Event>, Trouble>,
    /// The booleans of the SELinux policy; none without it.
    pub booleans: Vec<Boolean>,
}

mod keys;
mod mode;

pub use mode::Pending;

/// What the work area shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// The refusals found in the journal.
    Refusals,
    /// The booleans of the SELinux policy.
    Booleans,
}

pub struct AccessControlPanel {
    source: Arc<dyn Source>,
    switch: Arc<dyn Switch>,
    started: bool,
    /// None while it is being read.
    pub(crate) seen: Option<Seen>,
    pub(crate) cursor: usize,
    pub(crate) scroll: Scroll,
    pub(crate) view: View,
    pub(crate) booleans: BooleansView,
    pub(crate) asks: mpsc::Sender<Request>,
    waiting: Option<mpsc::Receiver<Request>>,
    /// A change to SELinux waiting for a yes.
    pub(crate) pending: Option<Pending>,
    /// What the last change said, and whether it went well.
    pub(crate) notice: Option<(String, bool)>,
}

impl AccessControlPanel {
    pub fn new() -> Self {
        Self::with(Arc::new(Disk), Arc::new(Bus))
    }

    pub(crate) fn with(source: Arc<dyn Source>, switch: Arc<dyn Switch>) -> Self {
        let (asks, waiting) = mpsc::channel(QUEUED);
        Self {
            source,
            switch,
            started: false,
            seen: None,
            cursor: 0,
            scroll: Scroll::default(),
            view: View::Refusals,
            booleans: BooleansView::default(),
            asks,
            waiting: Some(waiting),
            pending: None,
            notice: None,
        }
    }

    pub(crate) fn events(&self) -> &[Event] {
        match &self.seen {
            Some(Seen {
                events: Ok(events), ..
            }) => events,
            _ => &[],
        }
    }

    /// The event the cursor is on.
    pub(crate) fn selected(&self) -> Option<&Event> {
        self.events().get(self.cursor)
    }

    pub(super) fn step(&mut self, by: isize) {
        let last = self.events().len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(by).min(last);
    }

    /// Asks the job for a new reading. One already waiting is enough, so a full queue drops it.
    pub(super) fn read(&mut self) {
        self.seen = None;
        self.cursor = 0;
        self.scroll.reset();
        let _ = self.asks.try_send(Request::Read);
    }
}

impl Default for AccessControlPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl PanelView for AccessControlPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f023}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_group"),
            vec![
                Shortcut::new("j/k", t!("key_select")),
                Shortcut::new("m", t!("key_mode")),
                Shortcut::new("b", t!("key_booleans")),
                Shortcut::new("t", t!("key_toggle")),
                Shortcut::new("/", t!("key_filter")),
                Shortcut::new("r", t!("key_reread")),
            ],
        )]
    }

    /// Nothing is read until someone looks at the panel.
    fn on_open(&mut self) -> Vec<Job> {
        if std::mem::replace(&mut self.started, true) {
            return vec![];
        }
        let Some(asks) = self.waiting.take() else {
            return vec![];
        };
        self.read();
        vec![job::job(
            Arc::clone(&self.source),
            Arc::clone(&self.switch),
            asks,
        )]
    }

    /// While the question is open, every key is its answer.
    fn captures_text(&self) -> bool {
        self.pending.is_some() || self.booleans.form.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus == Focus::Work {
            self.keys(code);
        }
        vec![]
    }

    fn wants_mouse(&self) -> bool {
        true
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) -> Vec<Job> {
        match mouse.kind {
            MouseEventKind::ScrollDown => self.wheel(3),
            MouseEventKind::ScrollUp => self.wheel(-3),
            _ => {}
        }
        vec![]
    }

    fn apply(&mut self, message: sysdeck_panel::Message) {
        let Ok(message) = message.downcast::<Message>() else {
            return;
        };
        match *message {
            Message::Read(reading) => {
                let status = reading.status;
                self.seen = Some(Seen {
                    status,
                    events: reading.events,
                    booleans: reading.booleans,
                });
                self.cursor = 0;
                self.scroll.reset();
            }
            Message::Done(Ok(())) => self.notice = Some((t!("mode_done").into_owned(), true)),
            Message::Done(Err(reason)) => {
                self.notice = Some((t!("mode_failed", reason = reason).into_owned(), false));
            }
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}

#[cfg(test)]
mod booleans_tests;
#[cfg(test)]
mod tests;
