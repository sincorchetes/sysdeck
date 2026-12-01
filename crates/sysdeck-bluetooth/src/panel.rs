//! The Bluetooth panel's state and keys. Drawing is in [`crate::draw`].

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
};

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
    /// Why the last command did not work.
    pub(crate) notice: Option<String>,
    /// The device waiting for a yes to be forgotten.
    pub(crate) forgetting: Option<String>,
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
            notice: None,
            forgetting: None,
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

    fn send(&mut self, command: Command) {
        match self.commands.try_send(command) {
            Ok(()) => self.pending += 1,
            Err(_) => self.notice = Some(t!("busy").into_owned()),
        }
    }

    fn toggle_power(&mut self) {
        if let Some(adapter) = self.adapter() {
            let command = Command::Power {
                adapter: adapter.path.clone(),
                on: !adapter.powered,
            };
            self.send(command);
        }
    }

    fn toggle_scan(&mut self) {
        let Some(adapter) = self.adapter() else {
            return;
        };
        if !adapter.powered {
            self.notice = Some(t!("turn_on_first").into_owned());
            return;
        }
        let command = Command::Scan {
            adapter: adapter.path.clone(),
            on: !adapter.discovering,
        };
        self.send(command);
    }

    fn toggle_connection(&mut self) {
        let Some(device) = self.current() else {
            return;
        };
        let path = device.path.clone();
        let command = if device.connected {
            Command::Disconnect { device: path }
        } else {
            Command::Connect { device: path }
        };
        self.send(command);
    }

    fn toggle_trust(&mut self) {
        if let Some(device) = self.current() {
            let command = Command::Trust {
                device: device.path.clone(),
                on: !device.trusted,
            };
            self.send(command);
        }
    }

    fn ask_to_forget(&mut self) {
        self.forgetting = self.current().map(|d| d.path.clone());
    }

    fn forget(&mut self, device: String) {
        if let Some(adapter) = self.adapter() {
            let command = Command::Forget {
                adapter: adapter.path.clone(),
                device,
            };
            self.send(command);
        }
    }

    /// The name of the device waiting to be forgotten, for the question.
    pub(crate) fn forgetting_name(&self) -> Option<&str> {
        let path = self.forgetting.as_ref()?;
        self.devices()
            .iter()
            .find(|d| &d.path == path)
            .map(|d| d.alias.as_str())
    }
}

fn shortcut_groups() -> Vec<ShortcutGroup> {
    vec![ShortcutGroup::new(
        t!("keys_bluetooth"),
        vec![
            Shortcut::new("j/k", t!("key_select")),
            Shortcut::new("Enter/c", t!("key_connect")),
            Shortcut::new("t", t!("key_trust")),
            Shortcut::new("x", t!("key_forget")),
            Shortcut::new("s", t!("key_scan")),
            Shortcut::new("p", t!("key_power")),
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

    /// While a device waits for a yes, every key is an answer.
    fn captures_text(&self) -> bool {
        self.forgetting.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if let Some(device) = self.forgetting.take() {
            if code == KeyCode::Char('y') {
                self.forget(device);
            }
            return vec![];
        }
        self.notice = None;
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::Enter | KeyCode::Char('c') => self.toggle_connection(),
            KeyCode::Char('t') => self.toggle_trust(),
            KeyCode::Char('x') => self.ask_to_forget(),
            KeyCode::Char('s') => self.toggle_scan(),
            KeyCode::Char('p') => self.toggle_power(),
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
            Message::Done(result) => {
                self.pending = self.pending.saturating_sub(1);
                if let Err(reason) = result {
                    self.notice = Some(reason);
                }
            }
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod command_tests;
