//! The Boot panel's state and keys. Drawing is in [`crate::draw`].

use std::borrow::Cow;

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, LineForm, LineOutcome, PanelView, Shortcut, ShortcutGroup};

use crate::{
    ID,
    bus::Choice,
    commands::{self, Change},
    draw, job,
    job::Snapshot,
    nixos,
};

/// On the way to writing a command in the Terminal.
pub(crate) enum Handoff {
    Timeout(LineForm),
    /// The command, waiting for a yes before it is written.
    Write(String),
}

#[derive(Default)]
pub struct BootPanel {
    pub(crate) data: Option<Snapshot>,
    pub(crate) cursor: usize,
    /// A choice waiting for a yes.
    pub(crate) asking: Option<Choice>,
    pub(crate) handoff: Option<Handoff>,
    command: Option<String>,
    pub(crate) declarative: bool,
    pub(crate) busy: bool,
    pub(crate) note: Option<String>,
}

impl BootPanel {
    pub fn new() -> Self {
        Self {
            declarative: std::path::Path::new("/etc/NIXOS").exists(),
            ..Self::default()
        }
    }

    pub(crate) fn entries(&self) -> &[String] {
        let next = self.data.as_ref().and_then(|d| d.next.as_ref());
        next.map_or(&[], |n| &n.entries)
    }

    /// The question for what a key asks, if this machine takes it.
    fn offer(&mut self, code: KeyCode) {
        let Some(next) = self.data.as_ref().and_then(|d| d.next.as_ref()) else {
            return;
        };
        let (choice, possible) = match code {
            KeyCode::Char('f') => (Some(Choice::FirmwareSetup), next.can_setup),
            KeyCode::Char('c') => {
                let pending = next.entry.is_some() || next.firmware_setup;
                (pending.then_some(Choice::Nothing), true)
            }
            _ => {
                let entry = next.entries.get(self.cursor).cloned();
                (entry.map(Choice::Entry), next.can_entry)
            }
        };
        if possible {
            self.asking = choice;
        } else {
            self.note = Some(t!("not_offered").into_owned());
        }
    }

    /// Shows the command for a change, or says why there is none.
    fn prepare(&mut self, change: Change) {
        let Some(data) = &self.data else {
            return;
        };
        match commands::command(&change, &data.firmware, self.declarative) {
            Ok(command) => self.handoff = Some(Handoff::Write(command)),
            Err(refusal) => self.note = Some(t!(refusal.key()).into_owned()),
        }
    }

    fn change_key(&mut self, key: char) {
        match key {
            'd' => {
                if let Some(entry) = self.entries().get(self.cursor).cloned() {
                    self.prepare(Change::Default(entry));
                }
            }
            'u' => self.prepare(Change::ClearDefault),
            'e' => self.prepare(Change::Edit),
            _ => {
                let form = LineForm::new(t!("timeout_title"), t!("ask_timeout"));
                self.handoff = Some(Handoff::Timeout(form));
            }
        }
    }

    fn handoff_key(&mut self, handoff: Handoff, code: KeyCode) {
        match handoff {
            Handoff::Write(command) if code == KeyCode::Char('y') => self.command = Some(command),
            Handoff::Write(_) => {}
            Handoff::Timeout(mut form) => match form.handle_key(code) {
                LineOutcome::Open => self.handoff = Some(Handoff::Timeout(form)),
                LineOutcome::Cancelled => {}
                LineOutcome::Submit(text) => self.prepare(Change::Timeout(text)),
            },
        }
    }

    fn start(&mut self, choice: Option<Choice>) -> Vec<Job> {
        self.busy = true;
        vec![job::job(choice)]
    }
}

impl PanelView for BootPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f04b}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        let keys = [
            ("j/k", "keys.select"),
            ("Enter", "keys.entry"),
            ("f", "keys.setup"),
            ("c", "keys.cancel"),
            ("d", "keys.default"),
            ("u", "keys.unset"),
            ("t", "keys.timeout"),
            ("e", "keys.edit"),
            ("r", "keys.reload"),
        ];
        let list = keys
            .iter()
            .map(|(key, words)| Shortcut::new(*key, t!(*words)))
            .collect();
        vec![ShortcutGroup::new(t!("title"), list)]
    }

    fn on_open(&mut self) -> Vec<Job> {
        self.start(None)
    }

    fn captures_text(&self) -> bool {
        self.asking.is_some() || self.handoff.is_some()
    }

    fn take_command(&mut self) -> Option<String> {
        self.command.take()
    }

    fn nixos(&self) -> Option<String> {
        let data = self.data.as_ref().filter(|_| self.declarative)?;
        nixos::lines(&data.firmware)
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if let Some(choice) = self.asking.take() {
            if code == KeyCode::Char('y') {
                return self.start(Some(choice));
            }
            return vec![];
        }
        if let Some(handoff) = self.handoff.take() {
            self.handoff_key(handoff, code);
            return vec![];
        }
        self.note = None;
        match code {
            KeyCode::Char(key @ ('d' | 'u' | 't' | 'e')) => self.change_key(key),
            KeyCode::Char('j') | KeyCode::Down => {
                let last = self.entries().len().saturating_sub(1);
                self.cursor = (self.cursor + 1).min(last);
            }
            KeyCode::Char('k') | KeyCode::Up => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Char('r') if !self.busy => return self.start(None),
            KeyCode::Enter | KeyCode::Char('f' | 'c') if !self.busy => self.offer(code),
            _ => {}
        }
        vec![]
    }

    fn apply(&mut self, message: sysdeck_panel::Message) {
        let Ok(snapshot) = message.downcast::<Snapshot>() else {
            return;
        };
        self.busy = false;
        self.note = match &snapshot.failure {
            Some(reason) => Some(t!("failed", reason = reason).into_owned()),
            None => snapshot.chosen.then(|| t!("done").into_owned()),
        };
        self.data = Some(*snapshot);
        self.cursor = self.cursor.min(self.entries().len().saturating_sub(1));
    }

    fn nixos_note(&self) -> Option<Cow<'static, str>> {
        Some(t!("nixos_note"))
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}

#[cfg(test)]
mod tests;
