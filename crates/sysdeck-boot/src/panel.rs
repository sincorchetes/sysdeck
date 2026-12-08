//! The Boot panel's state and keys. Drawing is in [`crate::draw`].

use std::borrow::Cow;

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, PanelView, Shortcut, ShortcutGroup};

use crate::{ID, bus::Choice, draw, job, job::Snapshot};

#[derive(Default)]
pub struct BootPanel {
    pub(crate) data: Option<Snapshot>,
    pub(crate) cursor: usize,
    /// A choice waiting for a yes.
    pub(crate) asking: Option<Choice>,
    pub(crate) busy: bool,
    pub(crate) note: Option<String>,
}

impl BootPanel {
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
        self.asking.is_some()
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
        self.note = None;
        match code {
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
