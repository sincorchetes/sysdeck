//! State and `PanelView` implementation of the Firmware panel.

use std::{borrow::Cow, sync::Arc};

use crossterm::event::{KeyCode, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, LineForm, OptionForm, PanelView, Scroll, ShortcutGroup};
use tokio::sync::mpsc;

use crate::{
    ID,
    backend::{Action, Bus, Firmware, Trouble},
    draw,
    job::{self, Message},
    model::Snapshot,
    safety::DevicePin,
};

mod actions;
mod modals;
mod rows;
mod shortcuts;

pub(crate) use rows::{Key, Row};

const QUEUED: usize = 8;

pub(crate) enum Modal {
    YesNo {
        action: Action,
        flashing: bool,
        form: OptionForm,
    },
    CabPath {
        dev_name: String,
        short_id: String,
        pin: DevicePin,
        form: LineForm,
    },
    ConfirmId {
        expected: String,
        pin: DevicePin,
        action: Action,
        form: LineForm,
    },
}

pub struct FirmwarePanel {
    firmware: Arc<dyn Firmware>,
    started: bool,
    pub(crate) snapshot: Option<Snapshot>,
    pub(crate) trouble: Option<Trouble>,
    pub(crate) selected: Option<Key>,
    pub(crate) scroll: Scroll,
    pub(crate) modal: Option<Modal>,
    pub(crate) notice: Option<(String, bool)>,
    pub(crate) declarative: bool,
    actions: mpsc::Sender<Action>,
    waiting: Option<mpsc::Receiver<Action>>,
}

impl Default for FirmwarePanel {
    fn default() -> Self {
        Self::new()
    }
}

impl FirmwarePanel {
    pub fn new() -> Self {
        let mut panel = Self::with(Arc::new(Bus::default()));
        panel.declarative = std::path::Path::new("/etc/NIXOS").exists();
        panel
    }

    pub(crate) fn with(firmware: Arc<dyn Firmware>) -> Self {
        let (actions, waiting) = mpsc::channel(QUEUED);
        Self {
            firmware,
            started: false,
            snapshot: None,
            trouble: None,
            selected: None,
            scroll: Scroll::default(),
            modal: None,
            notice: None,
            declarative: false,
            actions,
            waiting: Some(waiting),
        }
    }

    pub(super) fn send(&mut self, action: Action, status_key: Option<&'static str>) -> bool {
        let queued = self.actions.try_send(action).is_ok();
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

impl PanelView for FirmwarePanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f2db}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        shortcuts::groups()
    }

    fn nixos(&self) -> Option<String> {
        crate::nixos::config(self.declarative)
    }

    fn on_open(&mut self) -> Vec<Job> {
        if std::mem::replace(&mut self.started, true) {
            return vec![];
        }
        let Some(actions) = self.waiting.take() else {
            return vec![];
        };
        vec![job::job(Arc::clone(&self.firmware), actions)]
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
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
        match &self.modal {
            Some(Modal::YesNo { form, .. }) => form.draw(frame, area),
            Some(Modal::CabPath { form, .. } | Modal::ConfirmId { form, .. }) => {
                form.draw(frame, area);
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests;
