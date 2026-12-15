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
pub use boot::{BootView, Listing};
pub use create::Creating;

/// Rows a page key moves.
mod view;

const PAGE: isize = 10;
/// Commands that can wait for the job.
const QUEUED_COMMANDS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Services,
    Timers,
    Boot,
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
