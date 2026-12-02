//! The Power panel's state and keys. Drawing is in [`crate::draw`].

use std::borrow::Cow;

use crossterm::event::{KeyCode, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{
    Frame,
    layout::{Position, Rect},
};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, Load, PanelView, Shortcut, ShortcutGroup};
use tokio::sync::mpsc;

use crate::{
    ID, draw,
    job::{self, Message},
    model::{Profile, Snapshot, order},
    power::{Command, Failure},
};

/// Commands that can wait for the job. A person does not press keys faster than the daemon
/// answers, so a full queue is a sign that something is stuck.
const QUEUED_COMMANDS: usize = 8;

pub struct PowerPanel {
    pub(crate) status: Load<Snapshot, Failure>,
    /// The profile the cursor is on, by its name, so that it stays on it when the list changes.
    selected: Option<String>,
    /// Commands sent and not answered yet.
    pub(crate) pending: usize,
    /// Why the last command did not work.
    pub(crate) notice: Option<String>,
    commands: mpsc::Sender<Command>,
    /// The other end of `commands`, until the job takes it when the panel is first shown.
    pub(crate) waiting: Option<mpsc::Receiver<Command>>,
    /// Where the profiles were drawn, to tell what a click is on.
    pub(crate) area: Rect,
}

impl Default for PowerPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl PowerPanel {
    pub fn new() -> Self {
        let (commands, waiting) = mpsc::channel(QUEUED_COMMANDS);
        Self {
            status: Load::Idle,
            selected: None,
            pending: 0,
            notice: None,
            commands,
            waiting: Some(waiting),
            area: Rect::default(),
        }
    }

    pub(crate) fn snapshot(&self) -> Option<&Snapshot> {
        match &self.status {
            Load::Ready(snapshot) => Some(snapshot),
            _ => None,
        }
    }

    /// The profiles in the order they are shown.
    pub(crate) fn profiles(&self) -> Vec<&Profile> {
        let mut profiles: Vec<&Profile> = self
            .snapshot()
            .map_or(vec![], |s| s.profiles.iter().collect());
        profiles.sort_by_key(|p| order(&p.name));
        profiles
    }

    /// Where the cursor is: the profile chosen, or the one in use, or the first.
    pub(crate) fn cursor(&self) -> usize {
        let profiles = self.profiles();
        let chosen = self
            .selected
            .as_deref()
            .or_else(|| self.snapshot().map(|s| s.active.as_str()));
        profiles
            .iter()
            .position(|p| Some(p.name.as_str()) == chosen)
            .unwrap_or(0)
    }

    fn step(&mut self, delta: isize) {
        let profiles = self.profiles();
        if profiles.is_empty() {
            return;
        }
        let to = self
            .cursor()
            .saturating_add_signed(delta)
            .min(profiles.len() - 1);
        self.selected = Some(profiles[to].name.clone());
    }

    /// Uses the profile under the cursor, if it is not the one in use.
    fn choose(&mut self) {
        let Some(name) = self.profiles().get(self.cursor()).map(|p| p.name.clone()) else {
            return;
        };
        if self.snapshot().is_some_and(|s| s.active == name) {
            return;
        }
        self.send(Command::Set(name));
    }

    fn send(&mut self, command: Command) {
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

    fn click(&mut self, at: Position) {
        if !self.area.contains(at) {
            return;
        }
        let line = usize::from(at.y - self.area.y);
        if line < self.profiles().len() {
            self.selected = self.profiles().get(line).map(|p| p.name.clone());
            self.choose();
        }
    }
}

impl PanelView for PowerPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f0e7}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_power"),
            vec![
                Shortcut::new("j/k", t!("key_select")),
                Shortcut::new("Enter/Space/l", t!("key_use")),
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

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        self.notice = None;
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::Home => self.selected = self.profiles().first().map(|p| p.name.clone()),
            KeyCode::End => self.selected = self.profiles().last().map(|p| p.name.clone()),
            KeyCode::Enter | KeyCode::Right | KeyCode::Char(' ' | 'l') => self.choose(),
            KeyCode::Char('r') => self.send(Command::Refresh),
            _ => {}
        }
        vec![]
    }

    fn wants_mouse(&self) -> bool {
        true
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) -> Vec<Job> {
        match mouse.kind {
            MouseEventKind::ScrollDown => self.step(1),
            MouseEventKind::ScrollUp => self.step(-1),
            MouseEventKind::Down(MouseButton::Left) => {
                self.click(Position::new(mouse.column, mouse.row))
            }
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
            Message::Snapshot(Err(failure)) => self.status = Load::Failed(failure),
            Message::Done(result) => self.finish(result),
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}

#[cfg(test)]
mod tests;
