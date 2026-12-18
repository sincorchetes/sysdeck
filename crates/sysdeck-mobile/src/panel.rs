//! The Mobile panel's state and keys. Drawing is in [`crate::draw`].

use std::borrow::Cow;

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, Load, PanelView, Scroll, ShortcutGroup};
use tokio::sync::mpsc;

use crate::{
    ID, draw,
    job::{self, Message},
    model::{Deleting, Lock, Modem, Profile, Row, Snapshot},
    nm::{Command, Failure},
};

mod forms;
mod keys;
mod profile;
mod unlock;

use profile::ProfileForm;
use unlock::PinForm;

/// Commands that can wait for the job. A person does not press keys faster than
/// NetworkManager answers, so a full queue is a sign that something is stuck.
const QUEUED_COMMANDS: usize = 16;

pub struct MobilePanel {
    pub(crate) status: Load<Snapshot, Failure>,
    /// The line the cursor is on, by its key, so that it stays on it when the list reorders.
    selected: Option<String>,
    /// Commands sent and not answered yet.
    pub(crate) pending: usize,
    /// Why the last command did not work.
    pub(crate) notice: Option<String>,
    /// The profile whose settings were asked for and have not arrived yet.
    editing: Option<String>,
    /// The form where a profile is made or changed.
    pub(crate) profile_form: Option<ProfileForm>,
    /// The box where the PIN of a SIM is typed.
    pub(crate) pin_form: Option<PinForm>,
    /// The profile waiting for a yes to be deleted.
    pub(crate) deleting: Option<Deleting>,
    commands: mpsc::Sender<Command>,
    /// The other end of `commands`, until the job takes it when the panel is first shown.
    pub(crate) waiting: Option<mpsc::Receiver<Command>>,
    pub(crate) scroll: Scroll,
}

impl Default for MobilePanel {
    fn default() -> Self {
        Self::new()
    }
}

impl MobilePanel {
    pub fn new() -> Self {
        let (commands, waiting) = mpsc::channel(QUEUED_COMMANDS);
        Self {
            status: Load::Idle,
            selected: None,
            pending: 0,
            notice: None,
            editing: None,
            profile_form: None,
            pin_form: None,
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

    fn rows(&self) -> Vec<Row> {
        self.snapshot().map_or_else(Vec::new, Snapshot::rows)
    }

    /// Where the cursor is in the list: the chosen line, or the first one.
    pub(crate) fn cursor(&self) -> usize {
        let (Some(snapshot), Some(chosen)) = (self.snapshot(), &self.selected) else {
            return 0;
        };
        snapshot
            .rows()
            .iter()
            .position(|row| &snapshot.key(*row) == chosen)
            .unwrap_or(0)
    }

    pub(crate) fn current(&self) -> Option<Row> {
        self.rows().get(self.cursor()).copied()
    }

    pub(crate) fn modem(&self, at: usize) -> Option<&Modem> {
        self.snapshot()?.modems.get(at)
    }

    pub(crate) fn profile(&self, at: usize) -> Option<&Profile> {
        self.snapshot()?.profiles.get(at)
    }

    fn step(&mut self, delta: isize) {
        let rows = self.rows();
        if rows.is_empty() {
            return;
        }
        let to = self
            .cursor()
            .saturating_add_signed(delta)
            .min(rows.len() - 1);
        self.selected = self.snapshot().map(|s| s.key(rows[to]));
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

    /// Connects the line under the cursor: a modem with the first profile, a profile on the
    /// first modem that is not connected.
    fn connect(&mut self) {
        let Some(snapshot) = self.snapshot() else {
            return;
        };
        let (modem, profile) = match self.current() {
            Some(Row::Modem(at)) => (snapshot.modems.get(at), snapshot.profiles.first()),
            Some(Row::Profile(at)) => {
                let free = snapshot
                    .modems
                    .iter()
                    .find(|m| m.state != crate::model::LinkState::Connected);
                (free.or(snapshot.modems.first()), snapshot.profiles.get(at))
            }
            None => return,
        };
        let (Some(modem), Some(profile)) = (modem, profile) else {
            let missing = if modem.is_none() {
                "no_modems"
            } else {
                "no_profiles"
            };
            self.notice = Some(t!(missing).into_owned());
            return;
        };
        if modem.lock != Lock::None && modem.lock != Lock::Unknown {
            self.notice = Some(t!("sim_locked").into_owned());
            return;
        }
        let command = Command::Connect {
            device: modem.path.clone(),
            profile: profile.path.clone(),
        };
        self.send(command);
    }

    /// Takes the modem under the cursor down.
    fn disconnect(&mut self) {
        if let Some(Row::Modem(at)) = self.current()
            && let Some(modem) = self.modem(at)
        {
            let device = modem.path.clone();
            self.send(Command::Disconnect { device });
        }
    }

    /// Asks before deleting the profile under the cursor.
    fn ask_to_delete(&mut self) {
        if let Some(Row::Profile(at)) = self.current()
            && let Some(profile) = self.profile(at)
        {
            self.deleting = Deleting::of(profile);
        }
    }
}

impl PanelView for MobilePanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f012}"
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
        self.profile_form.is_some() || self.pin_form.is_some() || self.deleting.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if let Some(deleting) = self.deleting.take() {
            if code == KeyCode::Char('y') {
                self.send(Command::Delete {
                    path: deleting.path,
                    uuid: deleting.uuid,
                });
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
            KeyCode::Char('n') => self.new_profile(),
            KeyCode::Char('e') => self.edit_profile(),
            KeyCode::Char('x') => self.ask_to_delete(),
            KeyCode::Char('u') => self.ask_for_pin(),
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
mod profile_tests;
#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod unlock_tests;
