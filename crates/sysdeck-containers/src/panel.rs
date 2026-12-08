//! State and `PanelView` implementation of the Containers panel.

use std::{borrow::Cow, sync::Arc};

use crossterm::event::{KeyCode, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, LineForm, OptionForm, PanelView, Scroll, ShortcutGroup};
use tokio::sync::mpsc;

use crate::{
    ID,
    backend::{Action, Containers, SocketClient, Trouble},
    draw,
    job::{self, Message, Request},
    model::Snapshot,
    safety::TargetPin,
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
    ConfirmId {
        expected: String,
        pin: TargetPin,
        is_image: bool,
        form: LineForm,
    },
    Logs {
        name: String,
        lines: Vec<String>,
        at: usize,
        scroll: Scroll,
    },
}

pub struct ContainersPanel {
    containers: Arc<dyn Containers>,
    started: bool,
    pub(crate) snapshot: Option<Snapshot>,
    pub(crate) trouble: Option<Trouble>,
    pub(crate) selected: Option<Key>,
    pub(crate) scroll: Scroll,
    pub(crate) modal: Option<Modal>,
    pub(crate) notice: Option<(String, bool)>,
    pub(crate) pending_command: Option<String>,
    pub(crate) declarative: bool,
    requests: mpsc::Sender<Request>,
    waiting: Option<mpsc::Receiver<Request>>,
}

impl Default for ContainersPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl ContainersPanel {
    pub fn new() -> Self {
        let mut panel = Self::with(Arc::new(SocketClient::default()));
        panel.declarative = std::path::Path::new("/etc/NIXOS").exists();
        panel
    }

    pub(crate) fn with(containers: Arc<dyn Containers>) -> Self {
        let (requests, waiting) = mpsc::channel(QUEUED);
        Self {
            containers,
            started: false,
            snapshot: None,
            trouble: None,
            selected: None,
            scroll: Scroll::default(),
            modal: None,
            notice: None,
            pending_command: None,
            declarative: false,
            requests,
            waiting: Some(waiting),
        }
    }

    pub(super) fn send(&mut self, req: Request, status_key: Option<&'static str>) -> bool {
        let queued = self.requests.try_send(req).is_ok();
        if queued {
            if let Some(key) = status_key {
                self.notice = Some((t!(key).into_owned(), true));
            }
        } else {
            self.notice = Some((t!("busy").into_owned(), false));
        }
        queued
    }
}

impl PanelView for ContainersPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f1b3}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        shortcuts::groups()
    }

    fn nixos(&self) -> Option<String> {
        crate::nixos::config(self.declarative, self.snapshot.as_ref().map(|s| &s.info))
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
        vec![job::job(Arc::clone(&self.containers), requests)]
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
            Message::Done(Ok(())) => {
                self.notice = Some((t!("done").into_owned(), true));
            }
            Message::Logs {
                name,
                result: Ok(lines),
            } => {
                self.notice = None;
                let at = lines.len().saturating_sub(1);
                self.modal = Some(Modal::Logs {
                    name,
                    lines,
                    at,
                    scroll: Scroll::default(),
                });
            }
            Message::Logs {
                result: Err(trouble),
                ..
            } => {
                self.notice = Some((draw::trouble_text(&trouble), false));
            }
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
        match &mut self.modal {
            Some(Modal::YesNo { form, .. }) => form.draw(frame, area),
            Some(Modal::ConfirmId { form, .. }) => form.draw(frame, area),
            Some(Modal::Logs {
                name,
                lines,
                at,
                scroll,
            }) => {
                let inner_h = usize::from(area.height.saturating_sub(6).clamp(6, 26));
                scroll.reveal(*at, inner_h);
                draw::draw_logs_modal(name, lines, scroll, frame, area);
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests;
