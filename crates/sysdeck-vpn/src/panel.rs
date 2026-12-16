//! The VPN panel's state and keys. Drawing is in [`crate::draw`].

use std::{borrow::Cow, collections::VecDeque};

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_core::secrets::Question;
use sysdeck_panel::{
    Focus, IpForm, Job, LineForm, Load, PanelView, Scroll, SecretForm, ShortcutGroup,
};
use tokio::sync::mpsc;

use crate::{
    ID, draw,
    job::{self, Message},
    model::{Snapshot, Vpn},
    nm::{Command, Failure},
};

#[cfg(test)]
use crate::model::VpnState;

mod actions;
mod adding;
mod editing;
mod importing;
mod options;
mod secrets;
mod shortcuts;

/// Commands that can wait for the job. A person does not press keys faster than
/// NetworkManager answers, so a full queue is a sign that something is stuck.
const QUEUED_COMMANDS: usize = 16;

/// The VPN whose IP settings are edited, and what to do when they are saved.
struct Target {
    profile: String,
    name: String,
    /// The plugin it runs on, when its options are edited with rows of their own.
    plugin: Option<String>,
    /// Whether the VPN is up, so it is connected again and the settings apply now.
    reapply: bool,
}

pub struct VpnPanel {
    pub(crate) status: Load<Snapshot, Failure>,
    /// The VPN the cursor is on, by profile, so that it stays on it when the list reorders
    /// (one that connects moves up).
    selected: Option<String>,
    /// Commands sent and not answered yet.
    pub(crate) pending: usize,
    /// Why the last command did not work.
    pub(crate) notice: Option<String>,
    /// The VPN waiting for a yes to be deleted, by profile.
    pub(crate) deleting: Option<String>,
    /// The VPN whose settings were asked for, from the key press until the form closes.
    editing: Option<Target>,
    /// The form where the IP settings are edited.
    pub(crate) editor: Option<IpForm>,
    /// The options of the plugin being edited.
    options: options::Editing,
    /// The form where a VPN of a plugin is added.
    adding: adding::Adding,
    /// The box where the path of a VPN file is typed.
    pub(crate) importing: Option<LineForm>,
    /// What the last action did, when it went well.
    pub(crate) info: Option<String>,
    /// What NetworkManager asks for, waiting its turn.
    asking: VecDeque<Question>,
    /// The question on screen and the box where it is answered.
    pub(crate) secret: Option<(Question, SecretForm)>,
    commands: mpsc::Sender<Command>,
    /// The other end of `commands`, until the job takes it when the panel is first shown.
    pub(crate) waiting: Option<mpsc::Receiver<Command>>,
    pub(crate) scroll: Scroll,
}

impl Default for VpnPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl VpnPanel {
    pub fn new() -> Self {
        let (commands, waiting) = mpsc::channel(QUEUED_COMMANDS);
        Self {
            status: Load::Idle,
            selected: None,
            pending: 0,
            notice: None,
            deleting: None,
            editing: None,
            editor: None,
            options: options::Editing::default(),
            adding: adding::Adding::default(),
            importing: None,
            info: None,
            asking: VecDeque::new(),
            secret: None,
            commands,
            waiting: Some(waiting),
            scroll: Scroll::default(),
        }
    }

    pub(crate) fn vpns(&self) -> &[Vpn] {
        match &self.status {
            Load::Ready(snapshot) => &snapshot.vpns,
            _ => &[],
        }
    }

    /// Where the cursor is in the list: the chosen VPN, or the first one.
    pub(crate) fn cursor(&self) -> usize {
        let chosen = self.selected.as_ref();
        self.vpns()
            .iter()
            .position(|v| Some(&v.profile) == chosen)
            .unwrap_or(0)
    }

    pub(crate) fn current(&self) -> Option<&Vpn> {
        self.vpns().get(self.cursor())
    }

    /// The name of the VPN waiting to be deleted, for the question.
    pub(crate) fn deleting_name(&self) -> Option<&str> {
        let profile = self.deleting.as_ref()?;
        self.vpns()
            .iter()
            .find(|v| &v.profile == profile)
            .map(|v| v.name.as_str())
    }

    fn step(&mut self, delta: isize) {
        let vpns = self.vpns();
        if vpns.is_empty() {
            return;
        }
        let to = self
            .cursor()
            .saturating_add_signed(delta)
            .min(vpns.len() - 1);
        self.selected = Some(vpns[to].profile.clone());
    }

    /// Queues a command for the job; says so when the queue is full, and whether it was queued.
    fn send(&mut self, command: Command) -> bool {
        let queued = self.commands.try_send(command).is_ok();
        if queued {
            self.pending += 1;
        } else {
            self.notice = Some(t!("busy").into_owned());
        }
        queued
    }
}

impl PanelView for VpnPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f023}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        shortcuts::groups()
    }

    /// NetworkManager is only talked to once someone looks at the panel.
    fn on_open(&mut self) -> Vec<Job> {
        let Some(commands) = self.waiting.take() else {
            return vec![];
        };
        self.status = Load::Loading;
        vec![job::job(commands)]
    }

    /// While the form is open, or a VPN waits for a yes to be deleted, every key is an answer.
    fn captures_text(&self) -> bool {
        self.secret.is_some()
            || self.options.is_open()
            || self.adding.form.is_some()
            || self.importing.is_some()
            || self.editor.is_some()
            || self.deleting.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        self.next_question();
        if self.secret.is_some() {
            self.answer_secret(code);
            return vec![];
        }
        if self.importing.is_some() {
            self.answer_path(code);
            return vec![];
        }
        if self.adding.form.is_some() {
            self.answer_add(code);
            return vec![];
        }
        if self.options.is_open() {
            self.answer_options(code);
            return vec![];
        }
        if self.editor.is_some() {
            self.answer_editor(code);
            return vec![];
        }
        if let Some(profile) = self.deleting.take() {
            if code == KeyCode::Char('y') {
                self.delete(profile);
            }
            return vec![];
        }
        self.notice = None;
        self.info = None;
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::Enter | KeyCode::Char('c') => self.toggle(),
            KeyCode::Char('a') => self.ask_to_add(),
            KeyCode::Char('i') => self.ask_for_file(),
            KeyCode::Char('e') => self.edit(),
            KeyCode::Char('o') => self.edit_options(false),
            KeyCode::Char('O') => self.edit_options(true),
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
            Message::Options(result) => self.options_loaded(result),
            Message::Ask(question) => self.ask(question),
            Message::Imported(result) => self.imported(result),
            Message::Plugins(plugins) => self.plugins_loaded(plugins),
            Message::Created(result) => self.created(result),
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        self.next_question();
        draw::draw(self, frame, area);
        if let Some(form) = &self.importing {
            form.draw(frame, area);
        }
        if let Some(form) = &self.adding.form {
            form.draw(frame, area);
        }
        if let Some(editor) = &self.editor {
            editor.draw(frame, area);
        }
        self.options.draw(frame, area);
        if let Some((_, form)) = &self.secret {
            form.draw(frame, area);
        }
    }
}

#[cfg(test)]
mod add_tests;
#[cfg(test)]
mod edit_tests;
#[cfg(test)]
mod guided_tests;
#[cfg(test)]
mod import_tests;
#[cfg(test)]
mod options_tests;
#[cfg(test)]
mod secret_tests;
#[cfg(test)]
pub(crate) mod tests;
