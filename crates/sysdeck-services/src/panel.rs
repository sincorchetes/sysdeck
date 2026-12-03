//! The Services panel's state and keys. Drawing is in [`crate::draw`].

use std::{borrow::Cow, sync::Arc};

use crossterm::event::{KeyCode, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_core::{
    dbus::UnitAction,
    units::{Enablement, ServiceEntry},
};
use sysdeck_panel::{
    Focus, Job, LineForm, LineOutcome, PanelView, Scroll, Shortcut, ShortcutGroup,
};
use tokio::sync::mpsc;

mod create;

use crate::{
    ID,
    bus::{Bus, Systemd},
    draw,
    job::{self, Command, Message},
    model::{Scope, Show, Snapshot},
};
pub use create::Creating;

/// Rows a page key moves.
const PAGE: isize = 10;
/// Commands that can wait for the job.
const QUEUED_COMMANDS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Services,
    Timers,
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
    pub(crate) creating: Option<Creating>,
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
        Self::with(Arc::new(Bus::default()))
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
            creating: None,
            selected: None,
            scroll: Scroll::default(),
            pending: None,
            notice: None,
            commands,
            waiting: Some(waiting),
        }
    }

    pub(crate) fn visible(&self) -> Vec<&ServiceEntry> {
        let needle = self.search.to_lowercase();
        self.snapshot.as_ref().map_or(vec![], |s| {
            s.services
                .iter()
                .filter(|x| self.scope.takes(x.user) && self.show.takes(x))
                .filter(|x| {
                    needle.is_empty()
                        || x.name.to_lowercase().contains(&needle)
                        || x.description.to_lowercase().contains(&needle)
                })
                .collect()
        })
    }

    pub(crate) fn cursor(&self) -> usize {
        let chosen = self.selected.as_ref();
        self.visible()
            .iter()
            .position(|s| Some(&(s.user, s.name.clone())) == chosen)
            .unwrap_or(0)
    }

    pub(crate) fn current(&self) -> Option<&ServiceEntry> {
        self.visible().get(self.cursor()).copied()
    }

    fn step(&mut self, delta: isize) {
        let keys: Vec<(bool, String)> = self
            .visible()
            .iter()
            .map(|s| (s.user, s.name.clone()))
            .collect();
        if keys.is_empty() {
            return;
        }
        let to = self
            .cursor()
            .saturating_add_signed(delta)
            .min(keys.len() - 1);
        self.selected = Some(keys[to].clone());
    }

    /// Asks for `command`, or sends it at once when it interrupts nothing.
    fn ask(&mut self, command: Command, question: Option<String>) {
        match question {
            Some(question) => self.pending = Some(Pending { question, command }),
            None => self.send(command),
        }
    }

    pub(super) fn send(&mut self, command: Command) {
        if self.commands.try_send(command).is_err() {
            self.notice = Some((t!("busy").into_owned(), false));
        }
    }

    fn control(&mut self, action: UnitAction) {
        let Some((unit, user)) = self.current().map(|s| (s.name.clone(), s.user)) else {
            return;
        };
        if self.current().is_some_and(|s| s.load == "not-loaded") && action != UnitAction::Restart {
            self.notice = Some((t!("not_loaded").into_owned(), false));
            return;
        }
        let question = action
            .needs_confirmation()
            .then(|| t!("confirm_action", action = t!(action.name()), unit = unit).into_owned());
        self.ask(Command::Control { unit, action, user }, question);
    }

    fn enablement(&mut self, change: Enablement) {
        let Some(service) = self.current() else {
            return;
        };
        let (unit, user, masked) = (service.name.clone(), service.user, service.is_masked());
        let change = match (change, masked) {
            (Enablement::Mask, true) => Enablement::Unmask,
            (Enablement::Enable | Enablement::Disable, true) => {
                self.notice = Some((t!("is_masked").into_owned(), false));
                return;
            }
            (change, _) => change,
        };
        let question = change
            .needs_confirmation()
            .then(|| t!("confirm_change", change = t!(change.name()), unit = unit).into_owned());
        self.ask(Command::Enablement { unit, change, user }, question);
    }

    /// A key while the question waits for a yes.
    fn answer(&mut self, code: KeyCode) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        if matches!(code, KeyCode::Char('y' | 'Y')) {
            self.send(pending.command);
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

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_services"),
            vec![
                Shortcut::new("j/k", t!("key_select")),
                Shortcut::new("u", t!("key_scope")),
                Shortcut::new("f", t!("key_filter")),
                Shortcut::new("/", t!("key_search")),
                Shortcut::new("t", t!("key_timers")),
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
            KeyCode::Char('t') => {
                self.view = match self.view {
                    View::Services => View::Timers,
                    View::Timers => View::Services,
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
