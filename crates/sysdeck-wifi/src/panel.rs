//! The WiFi panel's state and keys. Drawing is in [`crate::draw`].

use std::borrow::Cow;

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Ipv4Form, Job, Load, PanelView, Scroll, Shortcut, ShortcutGroup};
use tokio::sync::mpsc;

use crate::{
    ID, draw,
    job::{self, Message},
    model::{Interface, LinkState, Network, Snapshot},
    nm::{Command, Failure},
    prompt::Prompt,
    prompt_draw,
};

mod actions;
mod editing;

/// Commands that can wait for the job. A person does not press keys faster than
/// NetworkManager answers, so a full queue is a sign that something is stuck.
const QUEUED_COMMANDS: usize = 16;

/// The network whose settings are edited, and the profile that holds them.
struct Target {
    interface: String,
    name: String,
    profile: String,
    /// Whether it is the network connected now, so the settings are applied again.
    reapply: bool,
}

pub struct WifiPanel {
    pub(crate) status: Load<Snapshot, Failure>,
    /// The network the cursor is on, by name, so that it stays on it when the list
    /// reorders (signal strengths change all the time).
    selected: Option<String>,
    /// Commands sent and not answered yet.
    pub(crate) pending: usize,
    /// Why the last command did not work.
    pub(crate) notice: Option<String>,
    /// The network waiting for a yes to be forgotten, by name.
    pub(crate) forgetting: Option<String>,
    /// The password being typed to join a network.
    pub(crate) prompt: Option<Prompt>,
    /// The network whose settings were asked for, from the key press until the form closes.
    editing: Option<Target>,
    /// The form where the IPv4 settings are edited.
    pub(crate) editor: Option<Ipv4Form>,
    commands: mpsc::Sender<Command>,
    /// The other end of `commands`, until the job takes it when the panel is first shown.
    pub(crate) waiting: Option<mpsc::Receiver<Command>>,
    pub(crate) scroll: Scroll,
}

impl Default for WifiPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl WifiPanel {
    pub fn new() -> Self {
        let (commands, waiting) = mpsc::channel(QUEUED_COMMANDS);
        Self {
            status: Load::Idle,
            selected: None,
            pending: 0,
            notice: None,
            forgetting: None,
            prompt: None,
            editing: None,
            editor: None,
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

    pub(crate) fn interface(&self) -> Option<&Interface> {
        self.snapshot()?.interface.as_ref()
    }

    fn networks(&self) -> &[Network] {
        self.snapshot().map_or(&[], |s| &s.networks)
    }

    /// Where the cursor is in the list: the chosen network, or the first one.
    pub(crate) fn cursor(&self) -> usize {
        let chosen = self.selected.as_ref();
        self.networks()
            .iter()
            .position(|n| Some(&n.ssid) == chosen)
            .unwrap_or(0)
    }

    fn step(&mut self, delta: isize) {
        let networks = self.networks();
        if networks.is_empty() {
            return;
        }
        let to = self
            .cursor()
            .saturating_add_signed(delta)
            .min(networks.len() - 1);
        self.selected = Some(networks[to].ssid.clone());
    }

    /// Queues a command for the job; says so when the queue is full.
    fn send(&mut self, command: Command) {
        match self.commands.try_send(command) {
            Ok(()) => self.pending += 1,
            Err(_) => self.notice = Some(t!("busy").into_owned()),
        }
    }

    fn toggle_radio(&mut self) {
        let Some(snapshot) = self.snapshot() else {
            return;
        };
        if !snapshot.hardware_enabled {
            self.notice = Some(t!("hardware_off").into_owned());
            return;
        }
        let on = !snapshot.enabled;
        self.send(Command::Radio { on });
    }

    fn scan(&mut self) {
        let (Some(snapshot), Some(interface)) = (self.snapshot(), self.interface()) else {
            return;
        };
        if !snapshot.enabled {
            self.notice = Some(t!("turn_on_first").into_owned());
            return;
        }
        let interface = interface.path.clone();
        self.send(Command::Scan { interface });
    }

    fn disconnect(&mut self) {
        let Some(interface) = self.interface() else {
            return;
        };
        if matches!(
            interface.state,
            LinkState::Connected | LinkState::Connecting
        ) {
            let interface = interface.path.clone();
            self.send(Command::Disconnect { interface });
        }
    }

    fn finish(&mut self, result: Result<(), String>) {
        self.pending = self.pending.saturating_sub(1);
        if let Err(reason) = result {
            self.notice = Some(reason);
        }
    }
}

fn shortcut_groups() -> Vec<ShortcutGroup> {
    vec![ShortcutGroup::new(
        t!("keys_wifi"),
        vec![
            Shortcut::new("j/k", t!("key_select")),
            Shortcut::new("Enter/c", t!("key_connect")),
            Shortcut::new("e", t!("key_edit")),
            Shortcut::new("x", t!("key_forget")),
            Shortcut::new("s", t!("key_scan")),
            Shortcut::new("d", t!("key_disconnect")),
            Shortcut::new("p", t!("key_power")),
        ],
    )]
}

impl PanelView for WifiPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f1eb}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        shortcut_groups()
    }

    /// NetworkManager is only talked to once someone looks at the panel.
    fn on_open(&mut self) -> Vec<Job> {
        let Some(commands) = self.waiting.take() else {
            return vec![];
        };
        self.status = Load::Loading;
        vec![job::job(commands)]
    }

    /// While the password is typed, or a network waits for a yes to be forgotten, every
    /// key is an answer.
    fn captures_text(&self) -> bool {
        self.prompt.is_some() || self.forgetting.is_some() || self.editor.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if self.editor.is_some() {
            self.answer_editor(code);
            return vec![];
        }
        if self.prompt.is_some() {
            self.answer_prompt(code);
            return vec![];
        }
        if let Some(name) = self.forgetting.take() {
            if code == KeyCode::Char('y') {
                self.forget(&name);
            }
            return vec![];
        }
        self.notice = None;
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::Enter | KeyCode::Char('c') => self.connect_selected(),
            KeyCode::Char('x') => self.ask_to_forget(),
            KeyCode::Char('e') => self.edit(),
            KeyCode::Char('s') => self.scan(),
            KeyCode::Char('d') => self.disconnect(),
            KeyCode::Char('p') => self.toggle_radio(),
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
            Message::Loaded(result) => self.loaded(result),
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
        if let Some(form) = &self.editor {
            form.draw(frame, area);
        }
        if let Some(prompt) = &self.prompt {
            prompt_draw::draw(prompt, frame, area);
        }
    }
}

#[cfg(test)]
mod connect_tests;
#[cfg(test)]
mod edit_tests;
#[cfg(test)]
pub(crate) mod tests;
