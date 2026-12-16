//! The Btrfs tab: the filesystems and their subvolumes, and the keys that make filesystems,
//! add and take out devices, make subvolumes and snapshots, and remove them.

use std::{borrow::Cow, sync::Arc};

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, Load, PanelView, Scroll, ShortcutGroup};
use tokio::sync::mpsc;

use super::{
    bus::Bus,
    draw,
    model::{Row, Snapshot},
    storage::{Action, Trouble},
};
use crate::{
    confirm::Confirm,
    job::{self, Message, Source},
};
use forms::Form;

mod forms;
mod keys;
mod shortcuts;

pub(crate) use keys::words;

/// Commands waiting for the job.
const QUEUED: usize = 8;

pub struct BtrfsPanel {
    pub(crate) status: Load<Snapshot, Trouble>,
    /// The line the cursor is on, by what it is called, so that it stays on it.
    selected: Option<String>,
    /// Commands sent and not answered yet.
    pub(crate) pending: usize,
    pub(crate) notice: Option<String>,
    pub(crate) info: Option<String>,
    pub(crate) confirm: Option<Confirm<Action>>,
    form: Option<Form>,
    storage: Arc<Source<Snapshot, Action>>,
    commands: mpsc::Sender<Action>,
    waiting: Option<mpsc::Receiver<Action>>,
    pub(crate) scroll: Scroll,
}

impl BtrfsPanel {
    pub fn new() -> Self {
        Self::with(Arc::new(Bus::default()))
    }

    pub(crate) fn with(storage: Arc<Source<Snapshot, Action>>) -> Self {
        let (commands, waiting) = mpsc::channel(QUEUED);
        Self {
            status: Load::Idle,
            selected: None,
            pending: 0,
            notice: None,
            info: None,
            confirm: None,
            form: None,
            storage,
            commands,
            waiting: Some(waiting),
            scroll: Scroll::default(),
        }
    }

    pub(crate) fn snapshot(&self) -> Option<&Snapshot> {
        match &self.status {
            Load::Ready(snapshot) => Some(snapshot),
            _ => None,
        }
    }

    pub(crate) fn rows(&self) -> Vec<Row> {
        self.snapshot().map(Snapshot::rows).unwrap_or_default()
    }

    pub(crate) fn cursor(&self) -> usize {
        let Some(snapshot) = self.snapshot() else {
            return 0;
        };
        let chosen = self.selected.as_ref();
        snapshot
            .rows()
            .iter()
            .position(|row| snapshot.key(*row).as_ref() == chosen)
            .unwrap_or(0)
    }

    pub(crate) fn current(&self) -> Option<Row> {
        self.rows().get(self.cursor()).copied()
    }

    fn step(&mut self, delta: isize) {
        let rows = self.rows();
        if rows.is_empty() {
            return;
        }
        let to = self
            .cursor()
            .saturating_add_signed(delta)
            .min(rows.len() - 1);
        self.selected = self.snapshot().and_then(|s| s.key(rows[to]));
    }

    /// Queues a command for the job; says so when the queue is full.
    fn send(&mut self, action: Action) -> bool {
        let queued = self.commands.try_send(action).is_ok();
        if queued {
            self.pending += 1;
        } else {
            self.notice = Some(t!("busy").into_owned());
        }
        queued
    }

    fn arrived(&mut self, message: Message<Snapshot>) {
        match message {
            Message::State(Ok(snapshot)) => self.status = Load::Ready(snapshot),
            Message::State(Err(trouble)) => self.status = Load::Failed(trouble),
            Message::Done(result) => {
                self.pending = self.pending.saturating_sub(1);
                match result {
                    Ok(()) => self.info = Some(t!("done").into_owned()),
                    Err(trouble) => self.notice = Some(words(&trouble)),
                }
            }
        }
    }
}

impl Default for BtrfsPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl PanelView for BtrfsPanel {
    fn id(&self) -> &'static str {
        crate::btrfs::ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("btrfs_title")
    }

    fn icon(&self) -> &'static str {
        "\u{f1c0}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("btrfs_help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        shortcuts::groups()
    }

    /// UDisks2 is only talked to once someone looks at the tab.
    fn on_open(&mut self) -> Vec<Job> {
        let Some(commands) = self.waiting.take() else {
            return vec![];
        };
        self.status = Load::Loading;
        vec![job::job(
            Arc::clone(&self.storage),
            commands,
            crate::btrfs::ID,
        )]
    }

    fn captures_text(&self) -> bool {
        self.form.is_some() || self.confirm.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus == Focus::Work {
            self.press(code);
        }
        vec![]
    }

    fn apply(&mut self, message: sysdeck_panel::Message) {
        if let Ok(message) = message.downcast::<Message<Snapshot>>() {
            self.arrived(*message);
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
        if let Some(form) = &self.form {
            form.draw(frame, area);
        }
        if let Some(confirm) = &self.confirm {
            confirm.draw(frame, area);
        }
    }
}

#[cfg(test)]
mod tests;
