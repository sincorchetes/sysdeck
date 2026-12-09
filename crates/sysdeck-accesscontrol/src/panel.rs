//! The access control panel's state and keys. Drawing is in [`crate::draw`].

use std::{borrow::Cow, sync::Arc};

use crossterm::event::{KeyCode, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_core::security::mac::Status;
use sysdeck_panel::{Focus, Job, PanelView, Scroll, Shortcut, ShortcutGroup};
use tokio::sync::mpsc;

use crate::{
    ID, draw,
    event::Event,
    job::{self, Reading},
    journal::{Disk, Source, Trouble},
};

/// Rows a page key moves.
const PAGE: isize = 10;
/// Readings that can wait for the job.
const QUEUED: usize = 2;

/// What one reading gave.
pub struct Seen {
    pub status: Status,
    pub events: Result<Vec<Event>, Trouble>,
}

pub struct AccessControlPanel {
    source: Arc<dyn Source>,
    started: bool,
    /// None while it is being read.
    pub(crate) seen: Option<Seen>,
    pub(crate) cursor: usize,
    pub(crate) scroll: Scroll,
    asks: mpsc::Sender<()>,
    waiting: Option<mpsc::Receiver<()>>,
}

impl AccessControlPanel {
    pub fn new() -> Self {
        Self::with(Arc::new(Disk))
    }

    pub(crate) fn with(source: Arc<dyn Source>) -> Self {
        let (asks, waiting) = mpsc::channel(QUEUED);
        Self {
            source,
            started: false,
            seen: None,
            cursor: 0,
            scroll: Scroll::default(),
            asks,
            waiting: Some(waiting),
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

    fn step(&mut self, by: isize) {
        let last = self.events().len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(by).min(last);
    }

    /// Asks the job for a new reading. One already waiting is enough, so a full queue drops it.
    fn read(&mut self) {
        self.seen = None;
        self.cursor = 0;
        self.scroll.reset();
        let _ = self.asks.try_send(());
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
        vec![job::job(Arc::clone(&self.source), asks)]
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
            let Reading { status, events } = *reading;
            self.seen = Some(Seen { status, events });
            self.cursor = 0;
            self.scroll.reset();
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}

#[cfg(test)]
mod tests;
