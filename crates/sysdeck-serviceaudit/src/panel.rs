//! The service audit panel's state and keys. Drawing is in [`crate::draw`].

use std::{borrow::Cow, sync::Arc};

use crossterm::event::{KeyCode, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_core::security::{Audit, Report};
use sysdeck_panel::{Focus, Job, PanelView, Scroll, Shortcut, ShortcutGroup};
use tokio::sync::mpsc;

use crate::{
    ID,
    bus::{Auditor, Bus},
    draw,
    job::{self, Reading},
};

/// Rows a page key moves.
const PAGE: isize = 10;
/// Readings that can wait for the job.
const QUEUED: usize = 2;

pub struct ServiceAuditPanel {
    auditor: Arc<dyn Auditor>,
    started: bool,
    /// Whose services: the user's own manager, or the system's.
    pub(crate) user: bool,
    /// None while it is being read.
    pub(crate) result: Option<Result<Audit, String>>,
    pub(crate) cursor: usize,
    pub(crate) scroll: Scroll,
    asks: mpsc::Sender<bool>,
    waiting: Option<mpsc::Receiver<bool>>,
}

impl ServiceAuditPanel {
    pub fn new() -> Self {
        Self::with(Arc::new(Bus::default()))
    }

    pub(crate) fn with(auditor: Arc<dyn Auditor>) -> Self {
        let (asks, waiting) = mpsc::channel(QUEUED);
        Self {
            auditor,
            started: false,
            user: false,
            result: None,
            cursor: 0,
            scroll: Scroll::default(),
            asks,
            waiting: Some(waiting),
        }
    }

    /// The service the cursor is on.
    pub(crate) fn selected(&self) -> Option<&Report> {
        self.result
            .as_ref()?
            .as_ref()
            .ok()?
            .reports
            .get(self.cursor)
    }

    fn len(&self) -> usize {
        match &self.result {
            Some(Ok(audit)) => audit.reports.len(),
            _ => 0,
        }
    }

    fn step(&mut self, by: isize) {
        let last = self.len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(by).min(last);
    }

    /// Asks the job for a new reading of the services now chosen. A reading already waiting for
    /// the job is enough, so a full queue drops the ask.
    fn read(&mut self) {
        self.result = None;
        self.cursor = 0;
        self.scroll.reset();
        let _ = self.asks.try_send(self.user);
    }

    /// An answer about a manager that is no longer shown is dropped.
    fn take(&mut self, reading: Reading) {
        if reading.user == self.user {
            self.result = Some(reading.result);
            self.cursor = 0;
            self.scroll.reset();
        }
    }
}

impl Default for ServiceAuditPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl PanelView for ServiceAuditPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f002}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_audit"),
            vec![
                Shortcut::new("j/k", t!("key_select")),
                Shortcut::new("u", t!("key_scope")),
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
        vec![job::job(Arc::clone(&self.auditor), asks)]
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(PAGE),
            KeyCode::PageUp => self.step(-PAGE),
            KeyCode::Home => self.step(isize::MIN / 2),
            KeyCode::End => self.step(isize::MAX / 2),
            KeyCode::Char('u') => {
                self.user = !self.user;
                self.read();
            }
            KeyCode::Char('r') => self.read(),
            _ => {}
        }
        vec![]
    }

    fn wants_mouse(&self) -> bool {
        true
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) -> Vec<Job> {
        match mouse.kind {
            MouseEventKind::ScrollDown => self.step(3),
            MouseEventKind::ScrollUp => self.step(-3),
            _ => {}
        }
        vec![]
    }

    fn apply(&mut self, message: sysdeck_panel::Message) {
        if let Ok(reading) = message.downcast::<Reading>() {
            self.take(*reading);
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}

#[cfg(test)]
mod tests;
