//! The Audio panel's state and keys. Drawing is in [`crate::draw`].

use std::{borrow::Cow, sync::Arc};

use crossterm::event::{KeyCode, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, PanelView, Scroll, ShortcutGroup};
use tokio::sync::mpsc;

use crate::{
    ID, draw,
    job::{self, Message},
    model::Snapshot,
    pulse::Pulse,
    sound::{Action, Sound, Trouble},
};

mod act;
mod rows;
mod shortcuts;

pub(crate) use rows::{Key, Row};

/// Changes that can wait for the job.
const QUEUED: usize = 16;
/// Rows a page key moves.
const PAGE: isize = 10;

/// A change waiting for a yes.
pub struct Pending {
    pub question: String,
    pub action: Action,
}

pub struct AudioPanel {
    sound: Arc<dyn Sound>,
    started: bool,
    pub(crate) snapshot: Option<Snapshot>,
    /// Why the last reading failed, if it did.
    pub(crate) trouble: Option<Trouble>,
    /// What the cursor is on, by identity, so it stays there as the readings come.
    pub(crate) selected: Option<Key>,
    pub(crate) scroll: Scroll,
    pub(crate) pending: Option<Pending>,
    /// The system is configured by a declarative file (NixOS), told by `/etc/NIXOS`.
    declarative: bool,
    /// What the last change said, and whether it went well.
    pub(crate) notice: Option<(String, bool)>,
    actions: mpsc::Sender<Action>,
    waiting: Option<mpsc::Receiver<Action>>,
}

impl Default for AudioPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioPanel {
    pub fn new() -> Self {
        let mut panel = Self::with(Arc::new(Pulse));
        panel.declarative = std::path::Path::new("/etc/NIXOS").exists();
        panel
    }

    pub(crate) fn with(sound: Arc<dyn Sound>) -> Self {
        let (actions, waiting) = mpsc::channel(QUEUED);
        Self {
            sound,
            started: false,
            snapshot: None,
            trouble: None,
            selected: None,
            scroll: Scroll::default(),
            pending: None,
            declarative: false,
            notice: None,
            actions,
            waiting: Some(waiting),
        }
    }

    /// Queues a change for the job; says so when the queue is full.
    pub(super) fn send(&mut self, action: Action) -> bool {
        let queued = self.actions.try_send(action).is_ok();
        if !queued {
            self.notice = Some((t!("busy").into_owned(), false));
        }
        queued
    }
}

impl PanelView for AudioPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f028}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn nixos(&self) -> Option<String> {
        crate::nixos::config(self.snapshot.as_ref()?, self.declarative)
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        shortcuts::groups()
    }

    /// Nothing is read until someone looks at the panel.
    fn on_open(&mut self) -> Vec<Job> {
        if std::mem::replace(&mut self.started, true) {
            return vec![];
        }
        let Some(actions) = self.waiting.take() else {
            return vec![];
        };
        vec![job::job(Arc::clone(&self.sound), actions)]
    }

    /// While a question is open, every key is the answer to it.
    fn captures_text(&self) -> bool {
        self.pending.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if self.pending.is_some() {
            self.answer(code);
        } else {
            self.notice = None;
            self.press(code);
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
        let Ok(message) = message.downcast::<Message>() else {
            return;
        };
        match *message {
            Message::Snapshot(Ok(snapshot)) => {
                self.snapshot = Some(snapshot);
                self.trouble = None;
            }
            Message::Snapshot(Err(trouble)) => {
                self.snapshot = None;
                self.trouble = Some(trouble);
            }
            Message::Done(Err(trouble)) => {
                self.notice = Some((draw::trouble_text(&trouble), false));
            }
            Message::Done(Ok(())) => {}
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}

#[cfg(test)]
mod tests;
