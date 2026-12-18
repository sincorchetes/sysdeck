//! The panel: the entries of the keyring, and the keys that act on them.

use std::{
    borrow::Cow,
    time::{Duration, Instant},
};

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, Load, PanelView, Scroll, ShortcutGroup};
use tokio::sync::mpsc;

use crate::{
    ID, draw,
    job::{self, Command, Message},
    model::{Item, Snapshot, Vault},
};
use forms::Form;

mod actions;
mod forms;
mod messages;
mod shortcuts;

/// Commands waiting for the job.
const QUEUED_COMMANDS: usize = 8;

/// How often the service is told someone is here, at most.
const TOUCH_EVERY: Duration = Duration::from_secs(20);

pub struct KeyringPanel {
    pub(crate) status: Load<Snapshot>,
    /// The entry the cursor is on, by id, so it stays on it when the list changes.
    selected: Option<String>,
    /// Commands sent and not answered yet.
    pub(crate) pending: usize,
    pub(crate) notice: Option<String>,
    pub(crate) info: Option<String>,
    /// The entry waiting for a yes to be deleted.
    pub(crate) deleting: Option<Item>,
    /// A save was refused because the file changed, and what was refused is kept apart in memory
    /// until the keyring is locked: `R` would drop it, so it asks first.
    pub(crate) kept_apart: bool,
    /// `R` was pressed once with something kept apart and waits for a second one.
    pub(crate) discarding: bool,
    form: Option<Form>,
    /// What the user asked to copy, until the shell takes it.
    clipboard: Option<String>,
    touched: Option<Instant>,
    commands: mpsc::Sender<Command>,
    waiting: Option<mpsc::Receiver<Command>>,
    pub(crate) scroll: Scroll,
}

impl Default for KeyringPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl KeyringPanel {
    pub fn new() -> Self {
        let (commands, waiting) = mpsc::channel(QUEUED_COMMANDS);
        Self {
            status: Load::Idle,
            selected: None,
            pending: 0,
            notice: None,
            info: None,
            deleting: None,
            kept_apart: false,
            discarding: false,
            form: None,
            clipboard: None,
            touched: None,
            commands,
            waiting: Some(waiting),
            scroll: Scroll::default(),
        }
    }

    pub(crate) fn vault(&self) -> Vault {
        match &self.status {
            Load::Ready(snapshot) => snapshot.vault,
            _ => Vault::Missing,
        }
    }

    /// Whether the keyring opens with the password of the login.
    pub(crate) fn login_slot(&self) -> bool {
        matches!(&self.status, Load::Ready(snapshot) if snapshot.login_slot)
    }

    pub(crate) fn items(&self) -> &[Item] {
        match &self.status {
            Load::Ready(snapshot) => &snapshot.items,
            _ => &[],
        }
    }

    pub(crate) fn cursor(&self) -> usize {
        let chosen = self.selected.as_ref();
        self.items()
            .iter()
            .position(|item| Some(&item.id) == chosen)
            .unwrap_or(0)
    }

    pub(crate) fn current(&self) -> Option<&Item> {
        self.items().get(self.cursor())
    }

    fn step(&mut self, delta: isize) {
        let items = self.items();
        if items.is_empty() {
            return;
        }
        let to = self
            .cursor()
            .saturating_add_signed(delta)
            .min(items.len() - 1);
        self.selected = Some(items[to].id.clone());
    }

    /// Queues a command for the job; says so when the queue is full.
    fn send(&mut self, command: Command) -> bool {
        let queued = self.commands.try_send(command).is_ok();
        if queued {
            self.pending += 1;
        } else {
            self.notice = Some(t!("busy").into_owned());
        }
        queued
    }

    /// Tells the service somebody is here, so it does not lock for being unused. Not for every
    /// key: once in a while is enough.
    fn touch(&mut self, now: Instant) {
        if self.vault() != Vault::Unlocked {
            return;
        }
        if self
            .touched
            .is_none_or(|last| now.duration_since(last) >= TOUCH_EVERY)
        {
            self.touched = Some(now);
            if self.commands.try_send(Command::Touch).is_ok() {
                self.pending += 1;
            }
        }
    }

    fn arrived(&mut self, message: Message) {
        match message {
            Message::State(Ok(snapshot)) => self.status = Load::Ready(snapshot),
            Message::State(Err(failure)) => {
                self.status = Load::Failed(messages::failure(&failure));
            }
            Message::Done(result) => {
                self.pending = self.pending.saturating_sub(1);
                match result {
                    Ok(done) => self.finished(done),
                    Err(job::Failure::NeedsPassword {
                        path,
                        tried,
                        confirmed,
                    }) => self.form = Some(Form::import_password(path, tried, confirmed)),
                    Err(job::Failure::Heavy {
                        path,
                        memory_mib,
                        lanes,
                    }) => self.form = Some(Form::import_heavy(path, memory_mib, lanes)),
                    Err(job::Failure::Changed) => {
                        self.kept_apart = true;
                        self.notice = Some(messages::failure(&job::Failure::Changed));
                    }
                    Err(failure) => self.notice = Some(messages::failure(&failure)),
                }
            }
        }
    }

    fn finished(&mut self, done: job::Done) {
        if let job::Done::Prepared(preview) = done {
            self.form = Some(Form::preview(*preview));
            return;
        }
        // Locking wipes what was kept apart.
        if done == job::Done::Locked {
            self.kept_apart = false;
        }
        // A touch is not something to tell the user about.
        if done != job::Done::Refreshed {
            self.info = Some(messages::done(&done));
        }
        if let job::Done::Copied { text, .. } = done {
            self.clipboard = Some(text.as_str().to_owned());
        }
    }
}

impl PanelView for KeyringPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f2c1}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        shortcuts::groups()
    }

    /// The service is only asked once someone looks at the panel.
    fn on_open(&mut self) -> Vec<Job> {
        let Some(commands) = self.waiting.take() else {
            return vec![];
        };
        self.status = Load::Loading;
        vec![job::job(commands)]
    }

    /// While a box is open, or an entry waits for a yes to be deleted, every key is an answer.
    fn captures_text(&self) -> bool {
        self.form.is_some() || self.deleting.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        self.touch(Instant::now());
        if self.form.is_some() {
            self.answer_form(code);
        } else if self.deleting.is_some() {
            self.answer_delete(code);
        } else {
            self.notice = None;
            self.info = None;
            self.act(code);
        }
        vec![]
    }

    fn take_clipboard(&mut self) -> Option<String> {
        self.clipboard.take()
    }

    fn apply(&mut self, message: sysdeck_panel::Message) {
        if let Ok(message) = message.downcast::<Message>() {
            self.arrived(*message);
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
        if let Some(form) = &self.form {
            form.draw(frame, area);
        }
    }
}

#[cfg(test)]
mod export_tests;
#[cfg(test)]
mod heavy_tests;
#[cfg(test)]
mod import_tests;
#[cfg(test)]
mod login_tests;
#[cfg(test)]
mod more_tests;
#[cfg(test)]
pub(crate) mod tests;
