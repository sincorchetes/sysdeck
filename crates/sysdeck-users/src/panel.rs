//! The Users panel's state and keys. Drawing is in [`crate::draw`].

use std::{borrow::Cow, sync::Arc};

use crossterm::event::{KeyCode, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, LineForm, OptionForm, PanelView, Scroll, ShortcutGroup};
use tokio::sync::mpsc;

use crate::{
    ID,
    accounts::{Accounts, Action, Bus},
    draw,
    job::{self, Message},
    model::Snapshot,
};

mod create;
mod delete;
mod groups;
mod rows;
mod shortcuts;

pub(crate) use groups::EditingMembers;
pub(crate) use rows::{Key, Row};

/// Changes that can wait for the job.
const QUEUED: usize = 8;

pub(crate) enum DeleteTarget {
    User {
        uid: u32,
        home: String,
        remove_files: bool,
    },
    Group,
}

/// The user or group being deleted: its name has to be typed first.
pub(crate) struct Deleting {
    pub target: DeleteTarget,
    pub name: String,
    pub form: LineForm,
}

pub struct UsersPanel {
    accounts: Arc<dyn Accounts>,
    started: bool,
    pub(crate) snapshot: Option<Snapshot>,
    /// Why the last reading failed, if it did.
    pub(crate) trouble: Option<crate::accounts::Trouble>,
    /// What the cursor is on, by identity, so it stays there as the readings come.
    pub(crate) selected: Option<Key>,
    pub(crate) scroll: Scroll,
    /// The form that makes a user, while it is open.
    pub(crate) creating: Option<OptionForm>,
    /// The form that makes a group, while it is open.
    pub(crate) creating_group: Option<OptionForm>,
    /// The form that changes the members of a group, while it is open.
    pub(crate) editing_members: Option<EditingMembers>,
    pub(crate) deleting: Option<Deleting>,
    /// What the last change said, and whether it went well.
    pub(crate) notice: Option<(String, bool)>,
    /// The system is configured by a declarative file (NixOS), told by `/etc/NIXOS`.
    pub(crate) declarative: bool,
    /// The lines of a user or group the form asked for, on a declarative system where nothing is
    /// written: shown by `#` until another key is pressed.
    pub(crate) suggestion: Option<String>,
    actions: mpsc::Sender<Action>,
    waiting: Option<mpsc::Receiver<Action>>,
}

impl Default for UsersPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl UsersPanel {
    pub fn new() -> Self {
        let mut panel = Self::with(Arc::new(Bus::default()));
        panel.declarative = std::path::Path::new("/etc/NIXOS").exists();
        panel
    }

    pub(crate) fn with(accounts: Arc<dyn Accounts>) -> Self {
        let (actions, waiting) = mpsc::channel(QUEUED);
        Self {
            accounts,
            started: false,
            snapshot: None,
            trouble: None,
            selected: None,
            scroll: Scroll::default(),
            creating: None,
            creating_group: None,
            editing_members: None,
            deleting: None,
            notice: None,
            declarative: false,
            suggestion: None,
            actions,
            waiting: Some(waiting),
        }
    }

    /// Queues a change for the job; says so when the queue is full.
    pub(super) fn send(&mut self, action: Action) -> bool {
        let queued = self.actions.try_send(action).is_ok();
        if !queued {
            self.notice = Some((t!("busy").into_owned(), false));
        }
        queued
    }

    fn modal_open(&self) -> bool {
        self.creating.is_some()
            || self.creating_group.is_some()
            || self.editing_members.is_some()
            || self.deleting.is_some()
    }
}

impl PanelView for UsersPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f0c0}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        shortcuts::groups()
    }

    fn nixos(&self) -> Option<String> {
        if let Some(suggestion) = &self.suggestion {
            return Some(suggestion.clone());
        }
        let snapshot = self.snapshot.as_ref()?;
        match self.current()? {
            Row::User(user) => crate::nixos::config(snapshot, user, self.declarative),
            Row::Group(group) => crate::nixos::group_config(group, self.declarative),
        }
    }

    /// Nothing is read until someone looks at the panel.
    fn on_open(&mut self) -> Vec<Job> {
        if std::mem::replace(&mut self.started, true) {
            return vec![];
        }
        let Some(actions) = self.waiting.take() else {
            return vec![];
        };
        vec![job::job(Arc::clone(&self.accounts), actions)]
    }

    /// While a form is open, every key is part of it.
    fn captures_text(&self) -> bool {
        self.modal_open()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if self.creating.is_some() {
            self.create_key(code);
        } else if self.creating_group.is_some() {
            self.create_group_key(code);
        } else if self.editing_members.is_some() {
            self.members_key(code);
        } else if self.deleting.is_some() {
            self.delete_key(code);
        } else {
            self.notice = None;
            self.suggestion = None;
            self.press(code);
        }
        vec![]
    }

    fn wants_mouse(&self) -> bool {
        !self.modal_open()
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
            Message::Done(Ok(())) => self.notice = Some((t!("done").into_owned(), true)),
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
        if let Some(form) = &self.creating {
            form.draw(frame, area);
        } else if let Some(form) = &self.creating_group {
            form.draw(frame, area);
        } else if let Some(editing) = &self.editing_members {
            editing.form.draw(frame, area);
        } else if let Some(deleting) = &self.deleting {
            deleting.form.draw(frame, area);
        }
    }
}

#[cfg(test)]
mod group_tests;
#[cfg(test)]
mod tests;
