//! State and `PanelView` implementation of the Apps panel.

use std::{borrow::Cow, sync::Arc};

use crossterm::event::{KeyCode, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_core::favorite_app::FavoriteApp;
use sysdeck_panel::{Focus, Job, LineForm, OptionForm, PanelView, Scroll, ShortcutGroup};
use tokio::sync::mpsc;

use crate::{
    ID,
    backend::{Action, Apps, Outcome, SessionApps, Trouble},
    draw,
    job::{self, Message, Request},
    model::Snapshot,
};

mod actions;
mod modals;
mod rows;
mod shortcuts;

pub(crate) use rows::{Key, Row};

const QUEUED: usize = 8;

pub(crate) enum PendingConfirm {
    Backend(Action),
    TerminalCommand(String),
}

pub(crate) enum Modal {
    YesNo {
        pending: PendingConfirm,
        form: OptionForm,
    },
    Filter(LineForm),
    EditFavorite {
        replacing: Option<String>,
        staged: Option<FavoriteApp>,
        form: OptionForm,
    },
}

pub struct AppsPanel {
    apps: Arc<dyn Apps>,
    started: bool,
    pub(crate) snapshot: Option<Snapshot>,
    pub(crate) trouble: Option<Trouble>,
    pub(crate) selected: Option<Key>,
    pub(crate) filter: String,
    pub(crate) scroll: Scroll,
    pub(crate) modal: Option<Modal>,
    pub(crate) notice: Option<(String, bool)>,
    pub(crate) pending_command: Option<String>,
    /// An application was started and nobody asked yet, which closes a launcher.
    launched: bool,
    pub(crate) declarative: bool,
    requests: mpsc::Sender<Request>,
    waiting: Option<mpsc::Receiver<Request>>,
}

impl Default for AppsPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl AppsPanel {
    pub fn new() -> Self {
        let mut panel = Self::with(Arc::new(SessionApps::default()));
        panel.declarative = std::path::Path::new("/etc/NIXOS").exists();
        panel
    }

    pub(crate) fn with(apps: Arc<dyn Apps>) -> Self {
        let (requests, waiting) = mpsc::channel(QUEUED);
        Self {
            apps,
            started: false,
            snapshot: None,
            trouble: None,
            selected: None,
            filter: String::new(),
            scroll: Scroll::default(),
            modal: None,
            notice: None,
            pending_command: None,
            launched: false,
            declarative: false,
            requests,
            waiting: Some(waiting),
        }
    }

    pub(super) fn send(&mut self, req: Request) -> bool {
        let queued = self.requests.try_send(req).is_ok();
        if !queued {
            self.notice = Some((t!("busy").into_owned(), false));
        }
        queued
    }
}

impl PanelView for AppsPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f135}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        shortcuts::groups(&self.filter)
    }

    fn nixos_note(&self) -> Option<Cow<'static, str>> {
        self.declarative.then(|| t!("nixos_note"))
    }

    fn take_launched(&mut self) -> bool {
        std::mem::take(&mut self.launched)
    }

    fn take_command(&mut self) -> Option<String> {
        self.pending_command.take()
    }

    fn on_open(&mut self) -> Vec<Job> {
        if std::mem::replace(&mut self.started, true) {
            return vec![];
        }
        let Some(requests) = self.waiting.take() else {
            return vec![];
        };
        vec![job::job(Arc::clone(&self.apps), requests)]
    }

    fn captures_text(&self) -> bool {
        self.modal.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if self.modal.is_some() {
            self.modal_key(code);
        } else {
            self.notice = None;
            self.press(code);
        }
        vec![]
    }

    fn wants_mouse(&self) -> bool {
        self.modal.is_none()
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
                self.trouble = None;
            }
            Message::Snapshot(Err(trouble)) => {
                self.snapshot = None;
                self.trouble = Some(trouble);
            }
            Message::Done(Err(trouble)) => {
                self.notice = Some((draw::trouble_text(&trouble), false));
            }
            Message::Done(Ok(outcome)) => {
                let text = match outcome {
                    Outcome::Launched(unit) => {
                        self.launched = true;
                        t!("launched", unit = unit).into_owned()
                    }
                    Outcome::Pinned { name, on: true } => t!("pinned_on", name = name).into_owned(),
                    Outcome::Pinned { name, on: false } => {
                        t!("pinned_off", name = name).into_owned()
                    }
                    Outcome::Done => t!("done").into_owned(),
                };
                self.notice = Some((text, true));
            }
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
        match &self.modal {
            Some(Modal::YesNo { form, .. } | Modal::EditFavorite { form, .. }) => {
                form.draw(frame, area);
            }
            Some(Modal::Filter(form)) => form.draw(frame, area),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests;
