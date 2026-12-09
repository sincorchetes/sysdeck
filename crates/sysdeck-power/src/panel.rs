//! The Power panel's state and keys. Drawing is in [`crate::draw`].

use std::borrow::Cow;

use crossterm::event::{KeyCode, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{
    Frame,
    layout::{Position, Rect},
};
use rust_i18n::t;
use sysdeck_core::{dbus::UnitAction, logind_dropin::Dropin, user_profile::UserProfile};
use sysdeck_panel::{Focus, Job, Load, PanelView, Shortcut, ShortcutGroup};
use tokio::sync::mpsc;

use crate::{
    ID,
    choice::Choosing,
    draw,
    job::{self, Message},
    model::{ChargeMode, Profile, Refusal, Saving, Snapshot, SystemProfile, order},
    power::{Command, Failure},
    profiles::ProfileForm,
};

/// Commands that can wait for the job. A person does not press keys faster than the daemon
/// answers, so a full queue is a sign that something is stuck.
const QUEUED_COMMANDS: usize = 8;

/// A line the cursor can be on: a profile of the daemon, or a system profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Row {
    Daemon(String),
    System(SystemProfile),
    Saving(Saving),
    Charge(ChargeMode),
    /// A profile of the user's, by its name.
    Mine(String),
}

pub struct PowerPanel {
    pub(crate) status: Load<Snapshot, Failure>,
    /// The row the cursor is on, so that it stays on it when the list changes.
    selected: Option<Row>,
    /// Commands sent and not answered yet.
    pub(crate) pending: usize,
    /// Why the last command did not work.
    pub(crate) notice: Option<String>,
    /// Whether the profile follows the supply on a laptop.
    pub(crate) auto: bool,
    /// The profiles the user made, the form that makes one, and the one asked about deleting.
    pub(crate) mine: Vec<UserProfile>,
    pub(crate) form: Option<ProfileForm>,
    pub(crate) asking: Option<String>,
    /// A form for the lid and idleness: of the session, or of the machine.
    pub(crate) session: Option<Box<dyn Choosing>>,
    /// What was chosen for the machine where it is only written in its configuration.
    pub(crate) proposed: Option<Dropin>,
    commands: mpsc::Sender<Command>,
    /// The other end of `commands`, until the job takes it when the panel is first shown.
    pub(crate) waiting: Option<mpsc::Receiver<Command>>,
    /// Where each row was drawn (the line of the screen), to tell what a click is on.
    pub(crate) hits: Vec<(u16, Row)>,
    /// The columns the rows were drawn in.
    pub(crate) columns: (u16, u16),
    /// The system is configured by a declarative file (NixOS), told by `/etc/NIXOS`.
    pub(crate) declarative: bool,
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
            auto: true,
            mine: vec![],
            form: None,
            asking: None,
            session: None,
            proposed: None,
            commands,
            waiting: Some(waiting),
            hits: vec![],
            columns: (0, 0),
            declarative: std::path::Path::new("/etc/NIXOS").exists(),
        }
    }

    pub(crate) fn snapshot(&self) -> Option<&Snapshot> {
        match &self.status {
            Load::Ready(snapshot) => Some(snapshot),
            _ => None,
        }
    }

    /// The profiles of the daemon, in the order they are shown.
    pub(crate) fn profiles(&self) -> Vec<&Profile> {
        let mut profiles: Vec<&Profile> = self
            .snapshot()
            .map_or(vec![], |s| s.profiles.iter().collect());
        profiles.sort_by_key(|p| order(&p.name));
        profiles
    }

    /// Every row, in the order they are drawn: the daemon's profiles, then the system's.
    pub(crate) fn rows(&self) -> Vec<Row> {
        let daemon = self
            .profiles()
            .into_iter()
            .map(|p| Row::Daemon(p.name.clone()));
        let system = self
            .snapshot()
            .and_then(|s| s.system.as_ref())
            .into_iter()
            .flat_map(|s| s.profiles.iter().map(|(p, _)| Row::System(*p)));
        let savings = self
            .snapshot()
            .and_then(|s| s.system.as_ref())
            .into_iter()
            .flat_map(|s| s.savings.iter().map(|(v, _)| Row::Saving(*v)));
        let charge = self
            .snapshot()
            .and_then(|s| s.system.as_ref())
            .and_then(|s| s.charge.as_ref())
            .into_iter()
            .flat_map(|c| c.modes.iter().map(|m| Row::Charge(*m)));
        let mine = self.mine.iter().map(|p| Row::Mine(p.name.clone()));
        daemon
            .chain(system)
            .chain(savings)
            .chain(charge)
            .chain(mine)
            .collect()
    }

    /// The row in use in each of the two lists, where the cursor starts.
    fn in_use(&self) -> Option<Row> {
        let snapshot = self.snapshot()?;
        Some(Row::Daemon(snapshot.active.clone()))
    }

    /// Where the cursor is: the row chosen, or the profile in use, or the first.
    pub(crate) fn cursor(&self) -> usize {
        let rows = self.rows();
        let chosen = self.selected.clone().or_else(|| self.in_use());
        rows.iter()
            .position(|r| Some(r) == chosen.as_ref())
            .unwrap_or(0)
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
        self.selected = Some(rows[to].clone());
    }

    /// Uses the profile under the cursor, if it is not the one in use.
    fn choose(&mut self) {
        let Some(row) = self.rows().get(self.cursor()).cloned() else {
            return;
        };
        let Some(snapshot) = self.snapshot() else {
            return;
        };
        match row {
            Row::Daemon(name) if snapshot.active != name => self.send(Command::Set(name)),
            Row::System(profile) => {
                let system = snapshot.system.as_ref();
                let state = system.and_then(|s| s.profiles.iter().find(|(p, _)| *p == profile));
                match (state, system.map(|s| s.active)) {
                    (Some((_, Some(Refusal::NeedsMains))), _) => {
                        self.notice = Some(t!("needs_mains").into_owned());
                    }
                    (Some((_, Some(_))), _) => self.notice = Some(t!("not_here").into_owned()),
                    (_, Some(Some(active))) if active == profile => {}
                    _ => self.send(Command::ApplySystem(profile)),
                }
            }
            Row::Saving(saving) => self.toggle_saving(saving),
            Row::Charge(mode) => self.choose_charge(mode),
            Row::Mine(name) => self.apply_profile(&name),
            Row::Daemon(_) => {}
        }
    }

    /// Restarts or stops the systemd unit that runs the scheduler of the CPU, if one does.
    fn scheduler_unit(&mut self, action: UnitAction) {
        let unit = self
            .snapshot()
            .and_then(|s| s.scheduler.as_ref())
            .and_then(|s| s.unit.clone());
        match unit {
            Some(unit) => self.send(Command::Scheduler { unit, action }),
            None => self.notice = Some(t!("scheduler_no_unit").into_owned()),
        }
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

    fn click(&mut self, at: Position) {
        let (from, to) = self.columns;
        if at.x < from || at.x >= to {
            return;
        }
        if let Some((_, row)) = self.hits.iter().find(|(y, _)| *y == at.y).cloned() {
            self.selected = Some(row);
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

    fn nixos(&self) -> Option<String> {
        match &self.proposed {
            Some(dropin) => Some(crate::logind_form::nixos(dropin)),
            None => crate::nixos::config(self.snapshot()?, self.declarative),
        }
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_power"),
            vec![
                Shortcut::new("j/k", t!("key_select")),
                Shortcut::new("Enter/Space/l", t!("key_use")),
                Shortcut::new("Click", t!("key_click")),
                Shortcut::new("r", t!("key_refresh")),
                Shortcut::new("i", t!("key_session")),
                Shortcut::new("I", t!("key_logind")),
                Shortcut::new("A", t!("key_auto")),
                Shortcut::new("n / e / x", t!("key_profiles")),
                Shortcut::new("R", t!("key_scheduler_restart")),
                Shortcut::new("X", t!("key_scheduler_stop")),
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
        if self.session.is_some() {
            self.type_in_session_form(code);
            return vec![];
        }
        if self.form.is_some() {
            self.type_in_form(code);
            return vec![];
        }
        if self.asking.is_some() {
            self.answer(code);
            return vec![];
        }
        self.notice = None;
        match code {
            KeyCode::Char('n') => self.new_profile(),
            KeyCode::Char('e') => self.edit_profile(),
            KeyCode::Char('x') => self.delete_profile(),
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::Home => self.selected = self.rows().first().cloned(),
            KeyCode::End => self.selected = self.rows().last().cloned(),
            KeyCode::Enter | KeyCode::Right | KeyCode::Char(' ' | 'l') => self.choose(),
            KeyCode::Char('r') => self.send(Command::Refresh),
            KeyCode::Char('i') => self.send(Command::ReadSession),
            KeyCode::Char('I') => self.send(Command::ReadLogind),
            KeyCode::Char('A') => self.toggle_auto(),
            KeyCode::Char('R') => self.scheduler_unit(UnitAction::Restart),
            KeyCode::Char('X') => self.scheduler_unit(UnitAction::Stop),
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
            Message::Snapshot(Ok(snapshot)) => {
                // "No unit" was true when the key was pressed; if this reading found one
                // (the scheduler had just restarted), the notice is stale.
                let found = snapshot
                    .scheduler
                    .as_ref()
                    .is_some_and(|s| s.unit.is_some());
                if found && self.notice.as_deref() == Some(t!("scheduler_no_unit").as_ref()) {
                    self.notice = None;
                }
                self.status = Load::Ready(snapshot);
            }
            Message::Snapshot(Err(failure)) => self.status = Load::Failed(failure),
            Message::Done(result) => self.finish(result),
            Message::Auto(on) => self.auto = on,
            Message::Profiles(mine) => self.mine = mine,
            Message::Session(session) => self.open_session_form(session),
            Message::Logind(system) => self.open_logind_form(system),
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
        if let Some(open) = &self.form {
            open.draw(frame, area);
        }
        if let Some(open) = &self.session {
            open.form().draw(frame, area);
        }
    }

    /// While a form or a question is open, every key is part of it.
    fn captures_text(&self) -> bool {
        self.form.is_some() || self.session.is_some() || self.asking.is_some()
    }
}

#[cfg(test)]
mod tests;
