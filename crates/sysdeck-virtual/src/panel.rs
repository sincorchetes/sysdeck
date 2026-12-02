//! The Virtual panel's state and keys. Drawing is in [`crate::draw`].

use std::borrow::Cow;

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, IpForm, Job, Load, PanelView, Scroll, ShortcutGroup};
use tokio::sync::mpsc;

use crate::{
    ID, draw,
    job::{self, Message},
    model::{Kind, Link, Snapshot},
    nm::{Command, Failure},
};

mod editing;
mod forms;
mod keys;
mod make;
mod tunnel;

use make::Maker;

/// Commands that can wait for the job. A person does not press keys faster than
/// NetworkManager answers, so a full queue is a sign that something is stuck.
const QUEUED_COMMANDS: usize = 16;

/// The interface whose settings are edited, and the profile that holds them.
#[derive(Clone)]
struct Target {
    interface: String,
    profile: String,
    /// Whether the interface is up, so it is applied again.
    reapply: bool,
    name: String,
}

pub struct VirtualPanel {
    pub(crate) status: Load<Snapshot, Failure>,
    /// The interface the cursor is on, by name, so that it stays on it when the list
    /// reorders (one that connects moves up).
    selected: Option<String>,
    /// Commands sent and not answered yet.
    pub(crate) pending: usize,
    /// Why the last command did not work.
    pub(crate) notice: Option<String>,
    /// The interface whose settings were asked for and have not arrived yet.
    editing: Option<Target>,
    /// The form where the IP settings are edited.
    pub(crate) editor: Option<IpForm>,
    /// The form where a bridge or a VLAN is made.
    pub(crate) maker: Option<Maker>,
    /// The interface waiting for a yes to be deleted.
    pub(crate) deleting: Option<(String, Kind)>,
    commands: mpsc::Sender<Command>,
    /// The other end of `commands`, until the job takes it when the panel is first shown.
    pub(crate) waiting: Option<mpsc::Receiver<Command>>,
    pub(crate) scroll: Scroll,
}

impl Default for VirtualPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl VirtualPanel {
    pub fn new() -> Self {
        let (commands, waiting) = mpsc::channel(QUEUED_COMMANDS);
        Self {
            status: Load::Idle,
            selected: None,
            pending: 0,
            notice: None,
            editing: None,
            editor: None,
            maker: None,
            deleting: None,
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

    pub(crate) fn links(&self) -> &[Link] {
        self.snapshot().map_or(&[], |s| &s.links)
    }

    /// Where the cursor is in the list: the chosen interface, or the first one.
    pub(crate) fn cursor(&self) -> usize {
        let chosen = self.selected.as_ref();
        self.links()
            .iter()
            .position(|l| Some(&l.name) == chosen)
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
        self.selected = Some(links[to].name.clone());
    }

    /// Queues a command for the job; says so when the queue is full.
    pub(crate) fn send(&mut self, command: Command) {
        match self.commands.try_send(command) {
            Ok(()) => self.pending += 1,
            Err(_) => self.notice = Some(t!("busy").into_owned()),
        }
    }

    fn finish(&mut self, result: Result<(), String>) {
        self.pending = self.pending.saturating_sub(1);
        if let Err(reason) = result {
            self.notice = Some(reason);
        }
    }

    /// Connects the interface under the cursor with its saved profile.
    fn connect(&mut self) {
        let Some(link) = self.current() else {
            return;
        };
        let Some(profile) = link.profile.clone() else {
            self.notice = Some(t!("no_profile").into_owned());
            return;
        };
        let interface = link.path.clone();
        self.send(Command::Connect { interface, profile });
    }

    /// Takes the interface under the cursor down.
    fn disconnect(&mut self) {
        let Some(link) = self.current().filter(|l| !l.path.is_empty()) else {
            return;
        };
        let interface = link.path.clone();
        self.send(Command::Disconnect { interface });
    }

    /// Asks before deleting the interface under the cursor, if it has a profile to delete.
    fn ask_to_delete(&mut self) {
        self.deleting = self
            .current()
            .filter(|link| link.profile.is_some())
            .map(|link| (link.name.clone(), link.kind));
    }
}

impl PanelView for VirtualPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f0e8}"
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

    /// While a form is open or a question waits, every key is an answer.
    fn captures_text(&self) -> bool {
        self.editor.is_some() || self.maker.is_some() || self.deleting.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if let Some((name, kind)) = self.deleting.take() {
            if code == KeyCode::Char('y') {
                self.send(Command::Delete { name, kind });
            }
            return vec![];
        }
        if self.answer_open_form(code) {
            return vec![];
        }
        self.notice = None;
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::Enter | KeyCode::Char('c') => self.connect(),
            KeyCode::Char('d') => self.disconnect(),
            KeyCode::Char('e') => self.edit(),
            KeyCode::Char('n') => self.new_bridge(),
            KeyCode::Char('v') => self.new_vlan(),
            KeyCode::Char('p') => self.new_pppoe(),
            KeyCode::Char('t') => self.new_tunnel(),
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
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
        self.draw_forms(frame, area);
    }
}

#[cfg(test)]
mod edit_tests;
#[cfg(test)]
mod make_tests;
#[cfg(test)]
mod pppoe_tests;
#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod tunnel_tests;
