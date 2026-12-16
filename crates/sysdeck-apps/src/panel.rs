//! State and `PanelView` implementation of the Apps panel.

use std::{borrow::Cow, sync::Arc};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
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
mod gpu;
mod launcher;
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
    Gpu(gpu::Pick),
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
    /// Said after the next start: the card remembered for it is gone, so it used the usual one.
    pub(crate) gpu_gone: Option<String>,
    /// A unit whose log the user asked to see, handed once to the shell.
    pub(crate) log_unit: Option<String>,
    /// An application was started and nobody asked yet, which closes a launcher.
    launched: bool,
    /// Drawn as a launcher: a search line and the results, and what is typed is the search.
    pub(crate) compact: bool,
    /// The launcher asked to be closed, which the shell takes as giving the focus back.
    release: bool,
    /// Where the list was drawn and the line each row is on, for a click to find its row.
    pub(crate) list_area: Rect,
    pub(crate) row_lines: Vec<usize>,
    pub(crate) declarative: bool,
    /// Where `/sys` is, for the graphics cards a program can be started on.
    pub(crate) sys_root: std::path::PathBuf,
    /// Where the EGL vendor files are, for the programs that talk to Wayland.
    pub(crate) egl_dirs: Vec<std::path::PathBuf>,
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
        panel.egl_dirs = sysdeck_core::gpu_select::egl_vendor_dirs();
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
            gpu_gone: None,
            log_unit: None,
            launched: false,
            compact: false,
            release: false,
            list_area: Rect::default(),
            row_lines: Vec::new(),
            declarative: false,
            sys_root: "/sys".into(),
            egl_dirs: vec![],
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

    fn show_compact(&mut self) {
        self.compact = true;
    }

    fn take_launched(&mut self) -> bool {
        std::mem::take(&mut self.launched)
    }

    fn take_focus_release(&mut self) -> bool {
        std::mem::take(&mut self.release)
    }

    fn take_log_unit(&mut self) -> Option<String> {
        self.log_unit.take()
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
        self.modal.is_some() || self.compact
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if self.modal.is_some() {
            self.modal_key(code);
        } else if self.compact {
            self.launcher_key(code);
        } else {
            self.notice = None;
            self.press(code);
        }
        vec![]
    }

    fn handle_key_event(&mut self, key: KeyEvent, focus: Focus) -> Vec<Job> {
        if self.compact && self.modal.is_none() && key.modifiers.contains(KeyModifiers::CONTROL) {
            if let KeyCode::Char(c) = key.code {
                self.launcher_chord(c);
            }
            return vec![];
        }
        self.handle_key(key.code, focus)
    }

    fn wants_mouse(&self) -> bool {
        self.modal.is_none()
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) -> Vec<Job> {
        match mouse.kind {
            MouseEventKind::ScrollDown => self.step(3),
            MouseEventKind::ScrollUp => self.step(-3),
            MouseEventKind::Down(MouseButton::Left) => self.click(mouse.column, mouse.row),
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
                        let said = t!("launched", unit = unit).into_owned();
                        self.gpu_gone
                            .take()
                            .map_or(said.clone(), |gone| format!("{said} {gone}"))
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
            Some(Modal::Gpu(pick)) => pick.form.draw(frame, area),
            Some(Modal::Filter(form)) => form.draw(frame, area),
            None => {}
        }
    }
}

#[cfg(test)]
mod gpu_terminal_tests;
#[cfg(test)]
mod gpu_tests;
#[cfg(test)]
mod launcher_tests;
#[cfg(test)]
mod log_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod unit_column_tests;
