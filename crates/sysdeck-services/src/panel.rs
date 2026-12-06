//! The Services panel's state and keys. Drawing is in [`crate::draw`].

use std::{borrow::Cow, sync::Arc};

use crossterm::event::{KeyCode, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_core::{dbus::UnitAction, units::Enablement};
use sysdeck_panel::{
    Focus, Job, LineForm, LineOutcome, PanelView, Scroll, Shortcut, ShortcutGroup,
};
use tokio::sync::mpsc;

mod audit;
mod boot;
mod commands;
mod create;
mod cursor;
mod nixos;

use crate::{
    ID,
    bus::{Bus, Systemd},
    draw,
    job::{self, Command, Message},
    model::{Scope, Show, Snapshot},
};
pub use audit::AuditView;
pub use boot::{BootView, Listing};
pub use create::Creating;

/// Rows a page key moves.
const PAGE: isize = 10;
/// Commands that can wait for the job.
const QUEUED_COMMANDS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Services,
    Timers,
    Boot,
    Audit,
}

/// A command waiting for a yes.
pub struct Pending {
    pub question: String,
    pub command: Command,
}

pub struct ServicesPanel {
    systemd: Arc<dyn Systemd>,
    started: bool,
    pub(crate) snapshot: Option<Snapshot>,
    /// Why the last reading failed, if it did.
    pub(crate) error: Option<String>,
    pub(crate) view: View,
    pub(crate) scope: Scope,
    pub(crate) show: Show,
    pub(crate) search: String,
    search_form: Option<LineForm>,
    pub(crate) boot: BootView,
    pub(crate) audit: AuditView,
    pub(crate) creating: Option<Creating>,
    /// Where the user's own unit files are, for reading back the ones the panel made.
    pub(crate) dir: Option<crate::files::UnitDir>,
    /// The system is configured by a declarative file (NixOS), told by `/etc/NIXOS`.
    pub(crate) declarative: bool,
    /// The service the cursor is on (whose it is, and its name), so that it stays on it as the
    /// readings come.
    selected: Option<(bool, String)>,
    pub(crate) scroll: Scroll,
    pub(crate) pending: Option<Pending>,
    /// What the last command said, and whether it went well.
    pub(crate) notice: Option<(String, bool)>,
    commands: mpsc::Sender<Command>,
    waiting: Option<mpsc::Receiver<Command>>,
}

impl Default for ServicesPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl ServicesPanel {
    pub fn new() -> Self {
        let mut panel = Self::with(Arc::new(Bus::default()));
        panel.dir = crate::files::UnitDir::of_user().ok();
        panel.declarative = std::path::Path::new("/etc/NIXOS").exists();
        panel
    }

    pub(crate) fn with(systemd: Arc<dyn Systemd>) -> Self {
        let (commands, waiting) = mpsc::channel(QUEUED_COMMANDS);
        Self {
            systemd,
            started: false,
            snapshot: None,
            error: None,
            view: View::Services,
            scope: Scope::User,
            show: Show::All,
            search: String::new(),
            search_form: None,
            boot: BootView::default(),
            audit: AuditView::default(),
            creating: None,
            dir: None,
            declarative: false,
            selected: None,
            scroll: Scroll::default(),
            pending: None,
            notice: None,
            commands,
            waiting: Some(waiting),
        }
    }

    pub(super) fn send(&mut self, command: Command) {
        if self.commands.try_send(command).is_err() {
            self.notice = Some((t!("busy").into_owned(), false));
        }
    }

    fn type_in(&mut self, code: KeyCode) {
        let Some(form) = self.search_form.as_mut() else {
            return;
        };
        match form.handle_key(code) {
            LineOutcome::Open => {}
            LineOutcome::Cancelled => self.search_form = None,
            LineOutcome::Submit(text) => {
                self.search_form = None;
                self.search = text.trim().to_owned();
                self.selected = None;
            }
        }
    }
}

impl PanelView for ServicesPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f085}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn nixos(&self) -> Option<String> {
        self.nixos_of_selection()
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_services"),
            vec![
                Shortcut::new("j/k", t!("key_select")),
                Shortcut::new("u", t!("key_scope")),
                Shortcut::new("f", t!("key_filter")),
                Shortcut::new("/", t!("key_search")),
                Shortcut::new("t", t!("key_timers")),
                Shortcut::new("a", t!("key_boot")),
                Shortcut::new("s", t!("key_audit")),
                Shortcut::new("r", t!("key_restart")),
                Shortcut::new("x", t!("key_stop")),
                Shortcut::new("l", t!("key_reload")),
                Shortcut::new("e / d", t!("key_enable")),
                Shortcut::new("m", t!("key_mask")),
                Shortcut::new("n / N", t!("key_new")),
            ],
        )]
    }

    /// Nothing is read until someone looks at the panel.
    fn on_open(&mut self) -> Vec<Job> {
        if std::mem::replace(&mut self.started, true) {
            return vec![];
        }
        let Some(commands) = self.waiting.take() else {
            return vec![];
        };
        vec![job::job(Arc::clone(&self.systemd), commands)]
    }

    /// While a box or a question is open, every key is part of it.
    fn captures_text(&self) -> bool {
        self.search_form.is_some() || self.pending.is_some() || self.creating.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if self.pending.is_some() {
            self.answer(code);
            return vec![];
        }
        if self.creating.is_some() {
            self.type_in_form(code);
            return vec![];
        }
        if self.search_form.is_some() {
            self.type_in(code);
            return vec![];
        }
        self.notice = None;
        match code {
            KeyCode::Char('a') => self.toggle_boot(),
            KeyCode::Char('s') => self.toggle_audit(),
            _ if self.view == View::Audit => self.audit_key(code),
            _ if self.view == View::Boot => self.boot_key(code),
            KeyCode::Char('t') => {
                self.view = match self.view {
                    View::Services => View::Timers,
                    _ => View::Services,
                };
            }
            KeyCode::Char('n') if self.view == View::Timers => self.new_timer(),
            KeyCode::Char('n') => self.new_service(),
            KeyCode::Char('N') => self.new_timer(),
            _ if self.view == View::Timers => {}
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(PAGE),
            KeyCode::PageUp => self.step(-PAGE),
            KeyCode::Home => self.step(isize::MIN / 2),
            KeyCode::End => self.step(isize::MAX / 2),
            KeyCode::Char('u') => {
                self.scope = self.scope.next();
                self.selected = None;
            }
            KeyCode::Char('f') => {
                self.show = self.show.next();
                self.selected = None;
            }
            KeyCode::Char('/') => {
                let form = LineForm::new(t!("search_title"), t!("search_question"));
                self.search_form = Some(form.prefilled(&self.search));
            }
            KeyCode::Char('r') => self.control(UnitAction::Restart),
            KeyCode::Char('x') => self.control(UnitAction::Stop),
            KeyCode::Char('l') => self.control(UnitAction::Reload),
            KeyCode::Char('e') => self.enablement(Enablement::Enable),
            KeyCode::Char('d') => self.enablement(Enablement::Disable),
            KeyCode::Char('m') => self.enablement(Enablement::Mask),
            _ => {}
        }
        vec![]
    }

    fn wants_mouse(&self) -> bool {
        true
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) -> Vec<Job> {
        match mouse.kind {
            MouseEventKind::ScrollDown if self.view == View::Boot => self.boot.wheel(KeyCode::Down),
            MouseEventKind::ScrollDown if self.view == View::Audit => self.audit.step(3),
            MouseEventKind::ScrollUp if self.view == View::Audit => self.audit.step(-3),
            MouseEventKind::ScrollUp if self.view == View::Boot => self.boot.wheel(KeyCode::Up),
            MouseEventKind::ScrollDown => self.step(3),
            MouseEventKind::ScrollUp => self.step(-3),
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
                self.snapshot = Some(snapshot);
                self.error = None;
            }
            Message::Snapshot(Err(reason)) => self.error = Some(reason),
            Message::Analysis(user, result) => self.boot.take(user, result),
            Message::Audit(user, result) => self.audit.take(user, result),
            Message::Done(Ok(None)) => self.notice = Some((t!("done").into_owned(), true)),
            Message::Done(Ok(Some(path))) => {
                self.notice = Some((t!("created", path = path).into_owned(), true));
            }
            Message::Done(Err(reason)) => {
                self.notice = Some((hint(&t!("failed", error = reason)), false));
            }
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
        if let Some(form) = &self.search_form {
            form.draw(frame, area);
        }
        if let Some(creating) = &self.creating {
            creating.form().draw(frame, area);
        }
    }
}

/// Where a change that systemd refused for a read-only file is decided instead.
fn hint(reason: &str) -> String {
    if reason.contains("Read-only") || reason.contains("read-only") {
        format!("{reason} {}", t!("read_only_hint"))
    } else {
        reason.to_owned()
    }
}

#[cfg(test)]
pub(crate) mod tests;
