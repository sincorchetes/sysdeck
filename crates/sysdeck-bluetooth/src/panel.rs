//! The Bluetooth panel's state and keys. Drawing is in [`crate::draw`], and what the keys
//! ask BlueZ to do is in [`actions`].

use std::borrow::Cow;

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, Load, PanelView, Scroll, Shortcut, ShortcutGroup};
use tokio::sync::mpsc;

use crate::{
    ID,
    bluez::{Command, Failure},
    draw,
    job::{self, Message},
    model::{Adapter, Device, Snapshot},
    prompt::Prompt,
    prompt_draw,
};

mod actions;

/// Commands that can wait for the job. A person does not press keys faster than BlueZ
/// answers, so a full queue is a sign that something is stuck.
const QUEUED_COMMANDS: usize = 16;

pub struct BluetoothPanel {
    pub(crate) status: Load<Snapshot, Failure>,
    /// The device the cursor is on, by path, so that it stays on it when the list
    /// reorders (a device that connects moves up).
    selected: Option<String>,
    /// Commands sent and not answered yet.
    pub(crate) pending: usize,
    /// The system is configured by a declarative file (NixOS), told by `/etc/NIXOS`.
    pub(crate) declarative: bool,
    /// Why the last command did not work.
    pub(crate) notice: Option<String>,
    /// The device waiting for a yes to be forgotten.
    pub(crate) forgetting: Option<String>,
    /// Whether the question of sharing the connection waits for a yes.
    pub(crate) sharing_question: bool,
    /// The device being paired, from the key press until BlueZ is done with it.
    pairing: Option<String>,
    /// What BlueZ is asking the user while it pairs.
    pub(crate) prompt: Option<Prompt>,
    commands: mpsc::Sender<Command>,
    /// The other end of `commands`, until the job takes it when the panel is first shown.
    pub(crate) waiting: Option<mpsc::Receiver<Command>>,
    pub(crate) scroll: Scroll,
}

impl Default for BluetoothPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl BluetoothPanel {
    pub fn new() -> Self {
        let (commands, waiting) = mpsc::channel(QUEUED_COMMANDS);
        Self {
            status: Load::Idle,
            selected: None,
            pending: 0,
            declarative: std::path::Path::new("/etc/NIXOS").exists(),
            notice: None,
            forgetting: None,
            sharing_question: false,
            pairing: None,
            prompt: None,
            commands,
            waiting: Some(waiting),
            scroll: Scroll::default(),
        }
    }

    pub(crate) fn adapter(&self) -> Option<&Adapter> {
        match &self.status {
            Load::Ready(snapshot) => snapshot.adapter.as_ref(),
            _ => None,
        }
    }

    fn devices(&self) -> &[Device] {
        match &self.status {
            Load::Ready(snapshot) => &snapshot.devices,
            _ => &[],
        }
    }

    /// Where the cursor is in the list: the chosen device, or the first one.
    pub(crate) fn cursor(&self) -> usize {
        let chosen = self.selected.as_ref();
        self.devices()
            .iter()
            .position(|d| Some(&d.path) == chosen)
            .unwrap_or(0)
    }

    fn current(&self) -> Option<&Device> {
        self.devices().get(self.cursor())
    }

    fn step(&mut self, delta: isize) {
        let devices = self.devices();
        if devices.is_empty() {
            return;
        }
        let last = devices.len() - 1;
        let to = self.cursor().saturating_add_signed(delta).min(last);
        self.selected = Some(devices[to].path.clone());
    }
}

fn shortcut_groups() -> Vec<ShortcutGroup> {
    vec![ShortcutGroup::new(
        t!("keys_bluetooth"),
        vec![
            Shortcut::new("j/k", t!("key_select")),
            Shortcut::new("Enter/c", t!("key_connect")),
            Shortcut::new("P", t!("key_pair")),
            Shortcut::new("t", t!("key_trust")),
            Shortcut::new("x", t!("key_forget")),
            Shortcut::new("s", t!("key_scan")),
            Shortcut::new("p", t!("key_power")),
            Shortcut::new("S", t!("key_share")),
            Shortcut::new("n", t!("key_network")),
        ],
    )]
}

impl PanelView for BluetoothPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f293}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn nixos(&self) -> Option<String> {
        match &self.status {
            Load::Ready(snapshot) => crate::nixos::config(snapshot, self.declarative),
            _ => None,
        }
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        shortcut_groups()
    }

    /// BlueZ is only talked to once someone looks at the panel.
    fn on_open(&mut self) -> Vec<Job> {
        let Some(commands) = self.waiting.take() else {
            return vec![];
        };
        self.status = Load::Loading;
        vec![job::job(commands)]
    }

    /// While BlueZ asks something, or a device waits for a yes to be forgotten, every key
    /// is an answer.
    fn captures_text(&self) -> bool {
        self.forgetting.is_some() || self.prompt.is_some() || self.sharing_question
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if self.prompt.is_some() {
            self.answer_prompt(code);
            return vec![];
        }
        if let Some(device) = self.forgetting.take() {
            if code == KeyCode::Char('y') {
                self.forget(device);
            }
            return vec![];
        }
        if std::mem::take(&mut self.sharing_question) {
            if code == KeyCode::Char('y') {
                self.share(true);
            }
            return vec![];
        }
        self.notice = None;
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::Enter | KeyCode::Char('c') => self.toggle_connection(),
            KeyCode::Char('P') => self.start_pairing(),
            KeyCode::Char('t') => self.toggle_trust(),
            KeyCode::Char('x') => self.ask_to_forget(),
            KeyCode::Char('s') => self.toggle_scan(),
            KeyCode::Char('p') => self.toggle_power(),
            KeyCode::Char('S') => self.toggle_sharing(),
            KeyCode::Char('n') => self.toggle_network(),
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
            Message::Done(command, result) => self.finish(&command, result),
            Message::Ask(request) => self.receive(request),
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
        if let Some(prompt) = &self.prompt {
            prompt_draw::draw(prompt, frame, area);
        }
    }
}

#[cfg(test)]
mod command_tests;
#[cfg(test)]
mod network_tests;
#[cfg(test)]
mod pairing_tests;
#[cfg(test)]
mod tests;
