//! The Ethernet panel's state and keys. Drawing is in [`crate::draw`].

use std::borrow::Cow;

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, IpForm, Job, Load, PanelView, Scroll, ShortcutGroup};
use tokio::sync::mpsc;

use crate::{
    ID,
    bond_form::BondForm,
    bond_form_draw, draw,
    job::{self, Message},
    model::{Link, LinkKind, LinkState, Snapshot},
    nm::{Command, Failure},
};

/// Commands that can wait for the job. A person does not press keys faster than
/// NetworkManager answers, so a full queue is a sign that something is stuck.
const QUEUED_COMMANDS: usize = 16;

/// The interface whose settings are edited, and the profile that holds them.
#[derive(Clone)]
struct Target {
    interface: String,
    name: String,
    profile: String,
    /// Whether the interface is connected with the profile, so it is applied again.
    reapply: bool,
}

pub struct EthernetPanel {
    pub(crate) status: Load<Snapshot, Failure>,
    /// The interface the cursor is on, by path, so that it stays on it when the list
    /// reorders (one that connects moves up).
    selected: Option<String>,
    /// Commands sent and not answered yet.
    pub(crate) pending: usize,
    /// Why the last command did not work.
    pub(crate) notice: Option<String>,
    /// The interface whose settings were asked for and have not arrived yet.
    editing: Option<Target>,
    /// How the saved profile of an interface behaves, being edited.
    behavior: behavior::Adjusting,
    /// The form where the IPv4 settings are edited.
    pub(crate) editor: Option<IpForm>,
    /// The form where a bond is made.
    pub(crate) bond_form: Option<BondForm>,
    /// The bond waiting for a yes to be deleted, by name.
    pub(crate) deleting: Option<String>,
    commands: mpsc::Sender<Command>,
    /// The other end of `commands`, until the job takes it when the panel is first shown.
    pub(crate) waiting: Option<mpsc::Receiver<Command>>,
    pub(crate) scroll: Scroll,
}

impl Default for EthernetPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl EthernetPanel {
    pub fn new() -> Self {
        let (commands, waiting) = mpsc::channel(QUEUED_COMMANDS);
        Self {
            status: Load::Idle,
            selected: None,
            pending: 0,
            notice: None,
            behavior: behavior::Adjusting::default(),
            editing: None,
            editor: None,
            bond_form: None,
            deleting: None,
            commands,
            waiting: Some(waiting),
            scroll: Scroll::default(),
        }
    }

    pub(crate) fn links(&self) -> &[Link] {
        match &self.status {
            Load::Ready(snapshot) => &snapshot.links,
            _ => &[],
        }
    }

    /// Where the cursor is in the list: the chosen interface, or the first one.
    pub(crate) fn cursor(&self) -> usize {
        let chosen = self.selected.as_ref();
        self.links()
            .iter()
            .position(|l| Some(&l.path) == chosen)
            .unwrap_or(0)
    }

    pub(crate) fn current(&self) -> Option<&Link> {
        self.links().get(self.cursor())
    }

    fn step(&mut self, delta: isize) {
        let links = self.links();
        if links.is_empty() {
            return;
        }
        let to = self
            .cursor()
            .saturating_add_signed(delta)
            .min(links.len() - 1);
        self.selected = Some(links[to].path.clone());
    }

    /// Queues a command for the job; says so when the queue is full.
    fn send(&mut self, command: Command) {
        match self.commands.try_send(command) {
            Ok(()) => self.pending += 1,
            Err(_) => self.notice = Some(t!("busy").into_owned()),
        }
    }

    /// Connects the interface under the cursor, if it is down and has a cable. A bond has
    /// no cable of its own, so it is only connected if it is down.
    fn connect(&mut self) {
        let Some(link) = self.current() else {
            return;
        };
        let is_bond = link.kind == LinkKind::Bond;
        match (link.state, link.carrier || is_bond) {
            (LinkState::Disconnected | LinkState::Unavailable, true) if is_bond => {
                self.send_connect();
            }
            (LinkState::Disconnected, true) => self.send_connect(),
            (LinkState::Disconnected | LinkState::Unavailable, false) => {
                self.notice = Some(t!("no_cable").into_owned());
            }
            _ => {}
        }
    }

    fn send_connect(&mut self) {
        let Some(link) = self.current() else {
            return;
        };
        let command = Command::Connect {
            interface: link.path.clone(),
            name: link.name.clone(),
            profile: link.profile.clone(),
        };
        self.send(command);
    }

    fn disconnect(&mut self) {
        let Some(link) = self.current() else {
            return;
        };
        if matches!(link.state, LinkState::Connected | LinkState::Connecting) {
            let interface = link.path.clone();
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

impl PanelView for EthernetPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f6ff}"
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

    /// While the form is open every key is for it.
    fn captures_text(&self) -> bool {
        self.editor.is_some()
            || self.behavior.form.is_some()
            || self.bond_form.is_some()
            || self.deleting.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if self.bond_form.is_some() {
            self.answer_bond_form(code);
            return vec![];
        }
        if let Some(name) = self.deleting.take() {
            if code == KeyCode::Char('y') {
                self.delete_bond(name);
            }
            return vec![];
        }
        if self.behavior.form.is_some() {
            self.answer_behavior(code);
            return vec![];
        }
        if self.editor.is_some() {
            self.answer_editor(code);
            return vec![];
        }
        self.notice = None;
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::Enter | KeyCode::Char('c') => self.connect(),
            KeyCode::Char('d') => self.disconnect(),
            KeyCode::Char('e') => self.edit(),
            KeyCode::Char('o') => self.adjust(),
            KeyCode::Char('b') => self.new_bond(),
            KeyCode::Char('x') => self.ask_to_delete(),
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
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
        if let Some(form) = &self.bond_form {
            bond_form_draw::draw(form, frame, area);
        }
        if let Some(form) = &self.behavior.form {
            form.draw(frame, area);
        }
        if let Some(editor) = &self.editor {
            editor.draw(frame, area);
        }
    }
}

mod behavior;
mod bonds;
mod editing;
mod keys;

#[cfg(test)]
mod behavior_tests;
#[cfg(test)]
mod bond_tests;
#[cfg(test)]
mod edit_tests;
#[cfg(test)]
pub(crate) mod tests;
