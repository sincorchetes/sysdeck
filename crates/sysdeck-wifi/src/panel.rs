//! The WiFi panel's state and keys. Drawing is in [`crate::draw`].

use std::{borrow::Cow, collections::VecDeque};

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_core::secrets::Question;
use sysdeck_panel::{Focus, IpForm, Job, Load, PanelView, Scroll, SecretForm, ShortcutGroup};
use tokio::sync::mpsc;

use crate::{
    ID, draw,
    hidden::HiddenForm,
    hotspot::HotspotForm,
    job::{self, Message},
    model::{Interface, Network, Snapshot},
    nm::{Command, Failure},
    prompt::Prompt,
};

#[cfg(test)]
use crate::model::LinkState;

mod actions;
mod behavior;
mod editing;
mod forms;
mod hotspot;
mod keyring;
mod keys;
mod login;
use login::Login;
mod secrets;

/// Commands that can wait for the job. A person does not press keys faster than
/// NetworkManager answers, so a full queue is a sign that something is stuck.
const QUEUED_COMMANDS: usize = 16;

/// The network whose settings are edited, and the profile that holds them.
#[derive(Clone)]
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
    /// The form where a network that hides its name is joined.
    pub(crate) hidden: Option<HiddenForm>,
    /// The form where the hotspot of this machine is set up.
    pub(crate) hotspot_form: Option<HotspotForm>,
    /// The form where the login of an 802.1X network is typed.
    pub(crate) login: Option<Login>,
    /// How the saved network behaves, being edited.
    behavior: behavior::Adjusting,
    /// The network whose settings were asked for, from the key press until the form closes.
    editing: Option<Target>,
    /// The form where the IPv4 settings are edited.
    pub(crate) editor: Option<IpForm>,
    /// Whether a new password goes to the keyring (when it is open) and not into the profile.
    pub(crate) keep: bool,
    /// What NetworkManager asks for, waiting its turn.
    asking: VecDeque<Question>,
    /// The question on screen and the box where it is answered.
    pub(crate) secret: Option<(Question, SecretForm)>,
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
            hidden: None,
            hotspot_form: None,
            login: None,
            behavior: behavior::Adjusting::default(),
            editing: None,
            editor: None,
            keep: true,
            asking: VecDeque::new(),
            secret: None,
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

    /// Queues a command for the job; says so when the queue is full. A new password goes to the
    /// keyring when the user wants that and the keyring is open, and into the profile when not.
    fn send(&mut self, command: Command) {
        let command = self.keeping(command);
        match self.commands.try_send(command) {
            Ok(()) => self.pending += 1,
            Err(_) => self.notice = Some(t!("busy").into_owned()),
        }
    }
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
        keys::shortcut_groups()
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
        self.secret.is_some()
            || self.prompt.is_some()
            || self.hidden.is_some()
            || self.login.is_some()
            || self.hotspot_form.is_some()
            || self.behavior.form.is_some()
            || self.forgetting.is_some()
            || self.editor.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        self.next_question();
        if self.answer_open_form(code) {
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
            KeyCode::Char('a') => self.add_hidden(),
            KeyCode::Char('H') => self.toggle_hotspot(),
            KeyCode::Char('K') => self.keep = !self.keep,
            KeyCode::Char('r') => self.check_connectivity(),
            KeyCode::Char('e') => self.edit(),
            KeyCode::Char('o') => self.adjust(),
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
            Message::Behavior(result) => self.behavior_loaded(result),
            Message::Ask(question) => self.ask(question),
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        self.next_question();
        draw::draw(self, frame, area);
        self.draw_forms(frame, area);
    }
}

#[cfg(test)]
mod behavior_tests;
#[cfg(test)]
mod connect_tests;
#[cfg(test)]
mod edit_tests;
#[cfg(test)]
mod hidden_tests;
#[cfg(test)]
mod hotspot_tests;
#[cfg(test)]
mod keyring_tests;
#[cfg(test)]
mod login_tests;
#[cfg(test)]
mod secret_tests;
#[cfg(test)]
pub(crate) mod tests;
