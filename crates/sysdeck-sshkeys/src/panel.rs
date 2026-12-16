//! The panel: the keys of the user, and the keys that act on them.

use std::borrow::Cow;

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, Load, PanelView, Scroll, ShortcutGroup};
use tokio::sync::mpsc;

use crate::{
    ID, draw,
    job::{self, Command, Message, Place},
    model::{Key, Snapshot},
};
use forms::{Form, Target};

mod actions;
mod forms;
#[cfg(test)]
mod key_tests;
mod messages;
mod shortcuts;

/// Commands waiting for the job.
const QUEUED_COMMANDS: usize = 8;

pub struct SshKeysPanel {
    pub(crate) status: Load<Snapshot>,
    /// The key the cursor is on, by name, so it stays on it when the list changes.
    selected: Option<String>,
    /// Commands sent and not answered yet.
    pub(crate) pending: usize,
    /// Why the last command did not work.
    pub(crate) notice: Option<String>,
    /// What the last command did, when it went well.
    pub(crate) info: Option<String>,
    /// The key waiting for a yes to be deleted, and the fingerprint the user saw.
    pub(crate) deleting: Option<Target>,
    form: Option<Form>,
    /// The line of a public key the user asked to copy, until the shell takes it.
    clipboard: Option<String>,
    /// What a new key is commented with: `user@host`.
    comment: String,
    commands: mpsc::Sender<Command>,
    waiting: Option<mpsc::Receiver<Command>>,
    pub(crate) scroll: Scroll,
}

impl Default for SshKeysPanel {
    fn default() -> Self {
        Self::new()
    }
}

/// `user@host` of this session, to comment a new key with.
fn user_at_host() -> String {
    let user = std::env::var("USER").unwrap_or_default();
    let host = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
    crate::model::clean(
        &format!("{user}@{}", host.trim()),
        crate::model::MAX_COMMENT,
    )
}

impl SshKeysPanel {
    pub fn new() -> Self {
        let (commands, waiting) = mpsc::channel(QUEUED_COMMANDS);
        Self {
            status: Load::Idle,
            selected: None,
            pending: 0,
            notice: None,
            info: None,
            deleting: None,
            form: None,
            clipboard: None,
            comment: user_at_host(),
            commands,
            waiting: Some(waiting),
            scroll: Scroll::default(),
        }
    }

    pub(crate) fn keys(&self) -> &[Key] {
        match &self.status {
            Load::Ready(snapshot) => &snapshot.keys,
            _ => &[],
        }
    }

    pub(crate) fn cursor(&self) -> usize {
        let chosen = self.selected.as_ref();
        self.keys()
            .iter()
            .position(|key| Some(&key.name) == chosen)
            .unwrap_or(0)
    }

    pub(crate) fn current(&self) -> Option<&Key> {
        self.keys().get(self.cursor())
    }

    fn target(&self) -> Option<Target> {
        self.current().map(|key| Target {
            name: key.name.clone(),
            fingerprint: key.fingerprint.clone(),
        })
    }

    fn step(&mut self, delta: isize) {
        let keys = self.keys();
        if keys.is_empty() {
            return;
        }
        let to = self
            .cursor()
            .saturating_add_signed(delta)
            .min(keys.len() - 1);
        self.selected = Some(keys[to].name.clone());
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

    fn arrived(&mut self, message: Message) {
        match message {
            Message::State(Ok(snapshot)) => self.status = Load::Ready(snapshot),
            Message::State(Err(reason)) => self.status = Load::Failed(reason),
            Message::Done(result) => {
                self.pending = self.pending.saturating_sub(1);
                match result {
                    Ok(done) => {
                        self.info = Some(messages::done(&done));
                        if let job::Done::Made(name) = done {
                            self.selected = Some(name);
                        }
                    }
                    Err(failure) => self.notice = Some(messages::failure(&failure)),
                }
            }
        }
    }
}

impl PanelView for SshKeysPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f084}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        shortcuts::groups()
    }

    /// The folder is only read once someone looks at the panel.
    fn on_open(&mut self) -> Vec<Job> {
        let Some(commands) = self.waiting.take() else {
            return vec![];
        };
        self.status = Load::Loading;
        vec![job::job(commands, Place::of_user())]
    }

    /// While a box is open, or a key waits for a yes to be deleted, every key is an answer.
    fn captures_text(&self) -> bool {
        self.form.is_some() || self.deleting.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if self.form.is_some() {
            self.answer_form(code);
            return vec![];
        }
        if self.deleting.is_some() {
            self.answer_delete(code);
            return vec![];
        }
        self.notice = None;
        self.info = None;
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::Enter | KeyCode::Char('c') => self.copy(),
            KeyCode::Char('g') => self.open_generate(),
            KeyCode::Char('e') => self.open_comment(),
            KeyCode::Char('p') => self.open_passphrase(),
            KeyCode::Char('a') => self.add_to_agent(),
            KeyCode::Char('u') => self.remove_from_agent(),
            KeyCode::Char('x') => self.deleting = self.target(),
            KeyCode::Char('r') => {
                self.send(Command::Refresh);
            }
            _ => {}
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
pub(crate) mod tests;
