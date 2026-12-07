//! State and `PanelView` implementation of the Disks panel.

use std::{borrow::Cow, sync::Arc};

use crossterm::event::{KeyCode, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{
    Focus, Job, LineForm, OptionForm, PanelView, Scroll, SecretForm, ShortcutGroup,
};
use tokio::sync::mpsc;

use crate::{
    ID, draw,
    job::{self, Message},
    model::{FsKind, Snapshot},
    storage::{Action, Bus, Storage, TargetGuard, Trouble},
};

mod actions;
mod forms;
mod forms_apply;
mod rows;
mod shortcuts;

pub(crate) use rows::{Key, Row};

const QUEUED: usize = 8;

pub(crate) enum FormKind {
    Format {
        block_path: String,
        short_name: String,
        guard: TargetGuard,
    },
    Table {
        disk_path: String,
        short_name: String,
        guard: TargetGuard,
    },
    Partition {
        disk_path: String,
        disk_short: String,
        offset: u64,
        max_size: u64,
    },
    Resize {
        part_path: String,
        short_name: String,
        current_size: u64,
        max_size: u64,
        has_filesystem: bool,
        guard: TargetGuard,
    },
}

pub(crate) enum SecretPurpose {
    Unlock {
        block_path: String,
    },
    NewPartition {
        disk_path: String,
        offset: u64,
        size: u64,
        fs: FsKind,
        label: String,
    },
    FormatEncrypted {
        block_path: String,
        short_name: String,
        fs: FsKind,
        label: String,
        guard: TargetGuard,
    },
}

pub(crate) enum Modal {
    Option {
        kind: FormKind,
        form: OptionForm,
    },
    Secret {
        purpose: SecretPurpose,
        form: SecretForm,
    },
    ConfirmName {
        expected: String,
        action: Action,
        form: LineForm,
    },
}

pub struct DisksPanel {
    storage: Arc<dyn Storage>,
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

impl Default for DisksPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl DisksPanel {
    pub fn new() -> Self {
        let mut panel = Self::with(Arc::new(Bus::default()));
        panel.declarative = std::path::Path::new("/etc/NIXOS").exists();
        panel
    }

    pub(crate) fn with(storage: Arc<dyn Storage>) -> Self {
        let (actions, waiting) = mpsc::channel(QUEUED);
        Self {
            storage,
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

    pub(super) fn send(&mut self, action: Action) -> bool {
        let queued = self.actions.try_send(action).is_ok();
        if !queued {
            self.notice = Some((t!("busy").into_owned(), false));
        }
        queued
    }
}

impl PanelView for DisksPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f0a0}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        shortcuts::groups()
    }

    fn nixos(&self) -> Option<String> {
        let snapshot = self.snapshot.as_ref()?;
        match self.current()? {
            Row::Block { block, .. } => crate::nixos::config(snapshot, block, self.declarative),
            _ => None,
        }
    }

    fn on_open(&mut self) -> Vec<Job> {
        if std::mem::replace(&mut self.started, true) {
            return vec![];
        }
        let Some(actions) = self.waiting.take() else {
            return vec![];
        };
        vec![job::job(Arc::clone(&self.storage), actions)]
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
            Some(Modal::Option { form, .. }) => form.draw(frame, area),
            Some(Modal::Secret { form, .. }) => form.draw(frame, area),
            Some(Modal::ConfirmName { form, .. }) => form.draw(frame, area),
            None => {}
        }
    }
}

#[cfg(test)]
mod part_tests;
#[cfg(test)]
mod tests;
