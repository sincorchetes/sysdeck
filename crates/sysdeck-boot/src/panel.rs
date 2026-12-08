//! The Boot panel's state and keys. What a key asks in each tab is in [`crate::tabs`].

use std::borrow::Cow;

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, LineForm, LineOutcome, PanelView, ShortcutGroup};

use crate::{
    ID,
    bus::Choice,
    commands::{self, Change, Command},
    draw, job,
    job::Snapshot,
    nixos, rows, shortcuts,
    tabs::{self, Act, Question, Tab},
};

/// On the way to writing a command in the Terminal.
pub(crate) enum Handoff {
    Typing(Question, LineForm),
    /// The command, waiting for a yes before it is written.
    Write(Command),
}

#[derive(Default)]
pub struct BootPanel {
    pub(crate) data: Option<Snapshot>,
    pub(crate) tab: Tab,
    pub(crate) cursor: usize,
    /// The firmware's order being prepared, not yet written.
    pub(crate) order: Option<Vec<u16>>,
    /// A choice for the next boot waiting for a yes.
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

    pub(crate) fn rows(&self) -> Vec<String> {
        let order = self.order.as_deref();
        self.data
            .as_ref()
            .map_or_else(Vec::new, |d| rows::of(self.tab, d, order))
    }

    fn step_tab(&mut self, delta: isize) {
        let uefi = self.data.as_ref().is_some_and(|d| d.firmware.uefi);
        let all = Tab::all(uefi);
        let at = all.iter().position(|t| *t == self.tab).unwrap_or(0);
        let next = (at + all.len()).saturating_add_signed(delta) % all.len();
        self.tab = all[next];
        self.cursor = 0;
        self.order = None;
    }

    fn move_cursor(&mut self, delta: isize) {
        let last = self.rows().len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(delta).min(last);
    }

    /// Moves the firmware entry under the cursor up or down in the order being prepared.
    fn move_entry(&mut self, delta: isize) {
        let Some(data) = &self.data else {
            return;
        };
        let mut order = tabs::ordered(data, self.order.as_deref());
        let to = self.cursor.saturating_add_signed(delta);
        if self.cursor < order.len() && to < order.len() && to != self.cursor {
            order.swap(self.cursor, to);
            self.cursor = to;
            self.order = Some(order);
            self.note = Some(t!("order_pending").into_owned());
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

    /// A choice for the next boot, if this machine takes it.
    fn offer(&mut self, choice: Choice) {
        let Some(next) = self.data.as_ref().and_then(|d| d.next.as_ref()) else {
            self.note = Some(t!("not_offered").into_owned());
            return;
        };
        let possible = match &choice {
            Choice::Entry(_) => next.can_entry,
            Choice::FirmwareSetup => next.can_setup,
            Choice::Nothing if next.entry.is_none() && !next.firmware_setup => return,
            Choice::Nothing => true,
        };
        if possible {
            self.asking = Some(choice);
        } else {
            self.note = Some(t!("not_offered").into_owned());
        }
    }

    fn tab_key(&mut self, code: KeyCode) {
        let Some(data) = &self.data else {
            return;
        };
        match tabs::key(self.tab, code, data, self.cursor, self.order.as_deref()) {
            Act::Nothing => {}
            Act::Next(choice) => self.offer(choice),
            Act::Change(change) => self.prepare(change),
            Act::Type(question) => {
                let form = LineForm::new(t!(self.tab.key()), t!(question.key()));
                self.handoff = Some(Handoff::Typing(question, form));
            }
        }
    }

    fn handoff_key(&mut self, handoff: Handoff, code: KeyCode) {
        match handoff {
            Handoff::Write(command) if code == KeyCode::Char('y') => {
                self.command = Some(command.line);
            }
            Handoff::Write(_) => {}
            Handoff::Typing(question, mut form) => match form.handle_key(code) {
                LineOutcome::Open => self.handoff = Some(Handoff::Typing(question, form)),
                LineOutcome::Cancelled => {}
                LineOutcome::Submit(text) => self.prepare(question.change(text)),
            },
        }
    }

    fn start(&mut self, choice: Option<Choice>) -> Vec<Job> {
        self.busy = true;
        vec![job::job(choice)]
    }

    fn work_key(&mut self, code: KeyCode) -> Vec<Job> {
        self.note = None;
        match code {
            KeyCode::Tab => self.step_tab(1),
            KeyCode::BackTab => self.step_tab(-1),
            KeyCode::Char('j') | KeyCode::Down => self.move_cursor(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_cursor(-1),
            KeyCode::Char('J') if self.tab == Tab::Firmware => self.move_entry(1),
            KeyCode::Char('K') if self.tab == Tab::Firmware => self.move_entry(-1),
            KeyCode::Char('r') if !self.busy => return self.start(None),
            _ if !self.busy => self.tab_key(code),
            _ => {}
        }
        vec![]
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
        match self.tab {
            Tab::Loader => t!("help.loader"),
            Tab::Firmware => t!("help.firmware"),
            Tab::Kernel => t!("help.kernel"),
            Tab::Secure => t!("help.secure"),
        }
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        shortcuts::groups()
    }

    fn on_open(&mut self) -> Vec<Job> {
        self.start(None)
    }

    fn captures_text(&self) -> bool {
        self.asking.is_some() || self.handoff.is_some()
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
        self.work_key(code)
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
        self.order = None;
        self.cursor = self.cursor.min(self.rows().len().saturating_sub(1));
    }

    fn take_command(&mut self) -> Option<String> {
        self.command.take()
    }

    fn nixos(&self) -> Option<String> {
        let data = self.data.as_ref().filter(|_| self.declarative)?;
        nixos::lines(&data.firmware, self.tab)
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
