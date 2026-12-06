//! The System panel's state and keys. Drawing is in [`crate::draw`].

use std::borrow::Cow;

use crossterm::event::{KeyCode, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, Load, PanelView, Shortcut, ShortcutGroup};
use tokio::sync::mpsc;

use crate::{
    ID,
    bus::Command,
    draw,
    edit::Editing,
    job::{self, Message},
    model::Snapshot,
};

/// Commands that can wait for the job. A person does not press keys faster than systemd
/// answers, so a full queue is a sign that something is stuck.
const QUEUED_COMMANDS: usize = 8;

/// A line the cursor can be on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Hostname,
    Pretty,
    Zone,
    Ntp,
    Language,
    Keymap,
}

impl Row {
    pub const ALL: [Row; 6] = [
        Row::Hostname,
        Row::Pretty,
        Row::Zone,
        Row::Ntp,
        Row::Language,
        Row::Keymap,
    ];
}

pub struct SystemPanel {
    pub(crate) status: Load<Snapshot, String>,
    /// The index of the row the cursor is on.
    pub(crate) selected: usize,
    /// Commands sent and not answered yet.
    pub(crate) pending: usize,
    /// Why the last command did not work, or what is wrong with what was typed.
    pub(crate) notice: Option<String>,
    pub(crate) editing: Option<Editing>,
    commands: mpsc::Sender<Command>,
    /// The other end of `commands`, until the job takes it when the panel is first shown.
    pub(crate) waiting: Option<mpsc::Receiver<Command>>,
    /// Where each row was drawn (the line of the screen), to tell what a click is on.
    pub(crate) hits: Vec<(u16, usize)>,
}

impl Default for SystemPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemPanel {
    pub fn new() -> Self {
        let (commands, waiting) = mpsc::channel(QUEUED_COMMANDS);
        Self {
            status: Load::Idle,
            selected: 0,
            pending: 0,
            notice: None,
            editing: None,
            commands,
            waiting: Some(waiting),
            hits: vec![],
        }
    }

    pub(crate) fn snapshot(&self) -> Option<&Snapshot> {
        match &self.status {
            Load::Ready(snapshot) => Some(snapshot),
            _ => None,
        }
    }

    pub(crate) fn row(&self) -> Row {
        Row::ALL[self.selected.min(Row::ALL.len() - 1)]
    }

    fn step(&mut self, delta: isize) {
        let last = Row::ALL.len() - 1;
        self.selected = self.selected.saturating_add_signed(delta).min(last);
    }

    pub(crate) fn send(&mut self, command: Command) {
        match self.commands.try_send(command) {
            Ok(()) => {
                self.pending += 1;
                self.notice = None;
            }
            Err(_) => self.notice = Some(t!("busy").into_owned()),
        }
    }

    fn finish(&mut self, result: Result<(), String>) {
        self.pending = self.pending.saturating_sub(1);
        if let Err(reason) = result {
            self.notice = Some(t!("failed_set", error = reason).into_owned());
        }
    }

    fn click(&mut self, y: u16) {
        if let Some((_, at)) = self.hits.iter().find(|(line, _)| *line == y).copied() {
            self.selected = at;
            self.act();
        }
    }
}

impl PanelView for SystemPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f108}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn nixos(&self) -> Option<String> {
        crate::nixos::config(self.snapshot()?)
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_system"),
            vec![
                Shortcut::new("j/k", t!("key_select")),
                Shortcut::new("Enter/Space/l", t!("key_change")),
                Shortcut::new("Click", t!("key_click")),
                Shortcut::new("r", t!("key_refresh")),
            ],
        )]
    }

    /// The bus is only talked to once someone looks at the panel.
    fn on_open(&mut self) -> Vec<Job> {
        let Some(commands) = self.waiting.take() else {
            return vec![];
        };
        self.status = Load::Loading;
        vec![job::job(commands)]
    }

    /// While a box is open, every key is part of it.
    fn captures_text(&self) -> bool {
        self.editing.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if self.editing.is_some() {
            self.type_in_form(code);
            return vec![];
        }
        self.notice = None;
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::Home => self.selected = 0,
            KeyCode::End => self.selected = Row::ALL.len() - 1,
            KeyCode::Enter | KeyCode::Right | KeyCode::Char(' ' | 'l') => self.act(),
            KeyCode::Char('r') => self.send(Command::Refresh),
            _ => {}
        }
        vec![]
    }

    fn wants_mouse(&self) -> bool {
        self.editing.is_none()
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) -> Vec<Job> {
        match mouse.kind {
            MouseEventKind::ScrollDown => self.step(1),
            MouseEventKind::ScrollUp => self.step(-1),
            MouseEventKind::Down(MouseButton::Left) => self.click(mouse.row),
            _ => {}
        }
        vec![]
    }

    fn apply(&mut self, message: sysdeck_panel::Message) {
        let Ok(message) = message.downcast::<Message>() else {
            return;
        };
        match *message {
            Message::Snapshot(Ok(snapshot)) => self.status = Load::Ready(snapshot),
            Message::Snapshot(Err(reason)) => self.status = Load::Failed(reason),
            Message::Done(result) => self.finish(result),
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
        if let Some(editing) = &self.editing {
            editing.form.draw(frame, area);
        }
    }
}

#[cfg(test)]
mod tests;
