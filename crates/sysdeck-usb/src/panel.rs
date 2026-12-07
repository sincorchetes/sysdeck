//! State and `PanelView` implementation of the USB & Thunderbolt panel.

use std::{borrow::Cow, sync::Arc};

use crossterm::event::{KeyCode, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, LineForm, OptionForm, PanelView, Scroll, ShortcutGroup};
use tokio::sync::mpsc;

use crate::{
    ID,
    backend::{Action, Bus, Peripherals, Trouble},
    draw,
    job::{self, Message},
    model::Snapshot,
    safety::UsbGuardPin,
};

mod actions;
mod modals;
mod rows;
mod shortcuts;

pub(crate) use rows::{Key, Row};

const QUEUED: usize = 8;

pub(crate) struct PolicyContext {
    pub dev_name: String,
    pub dev_token: String,
    pub risky_block: bool,
    pub is_root_hub: bool,
    pub pin: UsbGuardPin,
}

pub(crate) enum Modal {
    YesNo {
        action: Action,
        note_nixos: bool,
        form: OptionForm,
    },
    Policy {
        ctx: PolicyContext,
        form: OptionForm,
    },
    ConfirmId {
        expected: String,
        action: Action,
        note_nixos: bool,
        form: LineForm,
    },
}

pub struct UsbPanel {
    peripherals: Arc<dyn Peripherals>,
    started: bool,
    pub(crate) snapshot: Option<Snapshot>,
    pub(crate) trouble: Option<Trouble>,
    pub(crate) selected: Option<Key>,
    pub(crate) scroll: Scroll,
    pub(crate) modal: Option<Modal>,
    pub(crate) notice: Option<(String, bool)>,
    pub(crate) declarative: bool,
    /// When true, the next `Message::Done(Ok(()))` notes that on NixOS permanent rules go in `#`.
    pub(crate) pending_nixos_note: bool,
    actions: mpsc::Sender<Action>,
    waiting: Option<mpsc::Receiver<Action>>,
}

impl Default for UsbPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl UsbPanel {
    pub fn new() -> Self {
        let mut panel = Self::with(Arc::new(Bus::default()));
        panel.declarative = std::path::Path::new("/etc/NIXOS").exists();
        panel
    }

    pub(crate) fn with(peripherals: Arc<dyn Peripherals>) -> Self {
        let (actions, waiting) = mpsc::channel(QUEUED);
        Self {
            peripherals,
            started: false,
            snapshot: None,
            trouble: None,
            selected: None,
            scroll: Scroll::default(),
            modal: None,
            notice: None,
            declarative: false,
            pending_nixos_note: false,
            actions,
            waiting: Some(waiting),
        }
    }

    pub(super) fn send(&mut self, action: Action, note_nixos: bool) -> bool {
        let queued = self.actions.try_send(action).is_ok();
        if queued {
            self.pending_nixos_note = note_nixos;
        } else {
            self.notice = Some((t!("busy").into_owned(), false));
        }
        queued
    }
}

impl PanelView for UsbPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f287}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        shortcuts::groups()
    }

    fn nixos(&self) -> Option<String> {
        crate::nixos::config(self.snapshot.as_ref()?, self.declarative)
    }

    fn on_open(&mut self) -> Vec<Job> {
        if std::mem::replace(&mut self.started, true) {
            return vec![];
        }
        let Some(actions) = self.waiting.take() else {
            return vec![];
        };
        vec![job::job(Arc::clone(&self.peripherals), actions)]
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
                self.pending_nixos_note = false;
                self.notice = Some((draw::trouble_text(&trouble), false));
            }
            Message::Done(Ok(())) => {
                let text = if std::mem::take(&mut self.pending_nixos_note) {
                    t!("nixos_temp_note").into_owned()
                } else {
                    t!("done").into_owned()
                };
                self.notice = Some((text, true));
            }
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
        match &self.modal {
            Some(Modal::YesNo { form, .. } | Modal::Policy { form, .. }) => form.draw(frame, area),
            Some(Modal::ConfirmId { form, .. }) => form.draw(frame, area),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests;
