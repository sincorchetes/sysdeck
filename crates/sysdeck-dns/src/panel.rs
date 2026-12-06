//! The DNS panel's state and keys. Drawing is in [`crate::draw`].

use std::borrow::Cow;

use crossterm::event::{KeyCode, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{
    Focus, Job, LineForm, LineOutcome, Load, PanelView, Scroll, Shortcut, ShortcutGroup,
};
use tokio::sync::mpsc;

use crate::{
    ID,
    bus::Command,
    draw,
    job::{self, Message},
    model::{Answer, Snapshot},
    query,
};

/// Commands that can wait for the job. A person does not press keys faster than the resolver
/// answers, so a full queue is a sign that something is stuck.
const QUEUED_COMMANDS: usize = 8;

pub struct DnsPanel {
    pub(crate) status: Load<Snapshot, String>,
    /// What the last lookup came to, if there was one.
    pub(crate) looked: Option<Result<Answer, String>>,
    pub(crate) scroll: Scroll,
    /// Commands sent and not answered yet.
    pub(crate) pending: usize,
    /// The system is configured by a declarative file (NixOS), told by `/etc/NIXOS`.
    pub(crate) declarative: bool,
    pub(crate) notice: Option<String>,
    /// The box that takes the name to look up.
    pub(crate) form: Option<LineForm>,
    commands: mpsc::Sender<Command>,
    /// The other end of `commands`, until the job takes it when the panel is first shown.
    pub(crate) waiting: Option<mpsc::Receiver<Command>>,
}

impl Default for DnsPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl DnsPanel {
    pub fn new() -> Self {
        let (commands, waiting) = mpsc::channel(QUEUED_COMMANDS);
        Self {
            status: Load::Idle,
            looked: None,
            scroll: Scroll::default(),
            pending: 0,
            declarative: std::path::Path::new("/etc/NIXOS").exists(),
            notice: None,
            form: None,
            commands,
            waiting: Some(waiting),
        }
    }

    fn send(&mut self, command: Command) {
        match self.commands.try_send(command) {
            Ok(()) => {
                self.pending += 1;
                self.notice = None;
            }
            Err(_) => self.notice = Some(t!("busy").into_owned()),
        }
    }

    /// A key while the box is open: what is typed is checked before it is asked.
    fn type_in_form(&mut self, code: KeyCode) {
        self.notice = None;
        let Some(form) = self.form.as_mut() else {
            return;
        };
        match form.handle_key(code) {
            LineOutcome::Open => {}
            LineOutcome::Cancelled => self.form = None,
            LineOutcome::Submit(text) => match query::parse(&text) {
                Ok(parsed) => {
                    self.form = None;
                    self.send(Command::Lookup(parsed));
                }
                Err(_) => self.notice = Some(t!("not_a_name").into_owned()),
            },
        }
    }

    fn open_form(&mut self) {
        self.form = Some(LineForm::new(t!("lookup_title"), t!("lookup_question")));
    }
}

impl PanelView for DnsPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f0ac}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn nixos(&self) -> Option<String> {
        match &self.status {
            Load::Ready(snapshot) => crate::nixos::config(snapshot, self.declarative),
            _ => None,
        }
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_dns"),
            vec![
                Shortcut::new("j/k PgUp/PgDn", t!("key_scroll")),
                Shortcut::new("/ Enter", t!("key_lookup")),
                Shortcut::new("f", t!("key_flush")),
                Shortcut::new("x", t!("key_reset")),
                Shortcut::new("r", t!("key_refresh")),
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

    /// While the box is open, every key is part of it.
    fn captures_text(&self) -> bool {
        self.form.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if self.form.is_some() {
            self.type_in_form(code);
            return vec![];
        }
        self.notice = None;
        match code {
            KeyCode::Char('/' | 'l') | KeyCode::Enter => self.open_form(),
            KeyCode::Char('f') => self.send(Command::Flush),
            KeyCode::Char('x') => self.send(Command::ResetStatistics),
            KeyCode::Char('r') => self.send(Command::Refresh),
            KeyCode::Home => self.scroll.reset(),
            code => {
                self.scroll.handle_key(code);
            }
        }
        vec![]
    }

    fn wants_mouse(&self) -> bool {
        self.form.is_none()
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) -> Vec<Job> {
        match mouse.kind {
            MouseEventKind::ScrollDown => {
                self.scroll.handle_key(KeyCode::Down);
            }
            MouseEventKind::ScrollUp => {
                self.scroll.handle_key(KeyCode::Up);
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
            Message::Snapshot(Ok(snapshot)) => self.status = Load::Ready(snapshot),
            Message::Snapshot(Err(reason)) => self.status = Load::Failed(reason),
            Message::Looked(result) => {
                self.pending = self.pending.saturating_sub(1);
                self.looked = Some(result);
            }
            Message::Done(result) => {
                self.pending = self.pending.saturating_sub(1);
                if let Err(reason) = result {
                    self.notice = Some(t!("failed_set", error = reason).into_owned());
                }
            }
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
        if let Some(form) = &self.form {
            form.draw(frame, area);
        }
    }
}

#[cfg(test)]
mod tests;
