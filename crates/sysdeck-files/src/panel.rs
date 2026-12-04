//! The Files panel's state and keys. Drawing is in [`crate::draw`].

use std::{borrow::Cow, collections::HashMap, path::PathBuf, sync::Arc, time::Instant};

use crossterm::event::{KeyCode, MouseEvent};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, LineForm, LineOutcome, Load, PanelView, Scroll, ShortcutGroup};
use tokio::sync::mpsc;

use crate::{
    ID, draw,
    fs::{Disk, Filesystem},
    job::{self, Command, Message},
    model::{Listing, Preview, Sort, start_folder},
    send::{Bus, Courier},
};

mod install;
mod keys;
mod mouse;
mod nav;
pub(crate) mod send;
mod trash;
mod view;
mod work;

pub(crate) use send::Dialog;
pub(crate) use work::{Confirm, Work};

/// Commands that can wait for the job. Moving the cursor asks for a preview each time, so a
/// full queue only means the disk is slow: the answers that are no longer wanted are dropped.
const QUEUED_COMMANDS: usize = 64;
/// Most folders whose cursor is remembered.
const REMEMBERED: usize = 256;

/// What the line that is being typed is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Typing {
    Filter,
    Path,
    Create,
    Rename,
    Delete,
}

pub struct FilesPanel {
    disk: Arc<dyn Filesystem>,
    pub(crate) folder: PathBuf,
    /// The folder, once read, in the order asked for.
    pub(crate) entries: Load<Listing, String>,
    /// The folder above, for the column on the left.
    pub(crate) above: Option<Listing>,
    pub(crate) preview: Preview,
    /// Why the preview could not be read.
    pub(crate) preview_error: Option<String>,
    /// The entry under the cursor, by name, so that it stays on it when the folder changes.
    selected: Option<String>,
    /// Where the cursor was in the folders that were left, by name.
    remembered: HashMap<PathBuf, String>,
    pub(crate) show_hidden: bool,
    pub(crate) sort: Sort,
    pub(crate) filter: String,
    /// The line being typed, and what it is for.
    pub(crate) typing: Option<(Typing, LineForm)>,
    pub(crate) notice: Option<String>,
    /// The answers still wanted: an older one is dropped.
    wanted: Wanted,
    next_id: u64,
    commands: mpsc::Sender<Command>,
    /// The other end of `commands`, until the job takes it when the panel is first shown.
    pub(crate) waiting: Option<mpsc::Receiver<Command>>,
    pub(crate) scroll: Scroll,
    /// Where the three columns were drawn, to tell what a click is on.
    pub(crate) areas: Areas,
    /// The entry last clicked and when, to tell a double click.
    pub(crate) last_click: Option<(String, Instant)>,
    /// Marks, what was copied or cut, and what is being done to files.
    pub(crate) work: Work,
    /// A package file to be installed, until the shell takes it.
    package: Option<String>,
    /// The dialog for sending files, while it is open.
    pub(crate) send: Option<Dialog>,
    courier: Arc<dyn Courier>,
}

/// The screen area of each column, as last drawn.
#[derive(Default, Clone, Copy)]
pub(crate) struct Areas {
    pub(crate) above: Rect,
    pub(crate) here: Rect,
    pub(crate) there: Rect,
}

/// The ids of the answers that are still wanted.
#[derive(Default)]
struct Wanted {
    current: u64,
    above: u64,
    preview: u64,
    /// The file the preview is of, so it is not asked for again.
    previewed: Option<PathBuf>,
}

impl Default for FilesPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl FilesPanel {
    pub fn new() -> Self {
        Self::on(Arc::new(Disk::default()), start_folder())
    }

    /// A panel over `disk`, starting in `folder`.
    pub(crate) fn on(disk: Arc<dyn Filesystem>, folder: PathBuf) -> Self {
        let (commands, waiting) = mpsc::channel(QUEUED_COMMANDS);
        Self {
            disk,
            folder,
            entries: Load::Idle,
            above: None,
            preview: Preview::Nothing,
            preview_error: None,
            selected: None,
            remembered: HashMap::new(),
            show_hidden: false,
            sort: Sort::default(),
            filter: String::new(),
            typing: None,
            notice: None,
            wanted: Wanted::default(),
            next_id: 0,
            commands,
            waiting: Some(waiting),
            scroll: Scroll::default(),
            areas: Areas::default(),
            last_click: None,
            work: Work::default(),
            package: None,
            send: None,
            courier: Arc::new(Bus::new()),
        }
    }

    pub(crate) fn listing(&self) -> Option<&Listing> {
        match &self.entries {
            Load::Ready(listing) => Some(listing),
            _ => None,
        }
    }

    /// Queues a command for the job; says so, and returns `false`, when the queue is full.
    fn send(&mut self, command: Command) -> bool {
        let queued = self.commands.try_send(command).is_ok();
        if !queued {
            self.notice = Some(t!("busy").into_owned());
        }
        queued
    }

    fn id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }
}

impl PanelView for FilesPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f07b}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        keys::shortcut_groups()
    }

    /// The disk is only read once someone looks at the panel.
    fn on_open(&mut self) -> Vec<Job> {
        let Some(commands) = self.waiting.take() else {
            return vec![];
        };
        let folder = self.folder.clone();
        self.enter(folder);
        vec![job::job(
            commands,
            Arc::clone(&self.disk),
            Arc::clone(&self.courier),
        )]
    }

    /// While a line is typed, every key is part of it.
    fn captures_text(&self) -> bool {
        self.typing.is_some() || self.work.confirm.is_some() || self.send.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if self.send.is_some() {
            self.send_key(code);
            return vec![];
        }
        if self.typing.is_some() {
            self.type_in(code);
            return vec![];
        }
        if self.work.confirm.is_some() {
            self.confirm_key(code);
            return vec![];
        }
        self.notice = None;
        self.work.forget_info();
        self.press(code);
        vec![]
    }

    fn take_package_file(&mut self) -> Option<String> {
        self.package.take()
    }

    fn wants_mouse(&self) -> bool {
        true
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) -> Vec<Job> {
        if self.typing.is_none() && self.work.confirm.is_none() && self.send.is_none() {
            self.mouse(mouse);
        }
        vec![]
    }

    fn apply(&mut self, message: sysdeck_panel::Message) {
        let Ok(message) = message.downcast::<Message>() else {
            return;
        };
        match *message {
            Message::Listed { id, role, result } => self.listed(id, role, result),
            Message::Previewed { id, result } => self.previewed(id, result),
            Message::Operated { result } => self.operated(result),
            Message::Devices(result) => self.devices_came(result),
            Message::Progress(step) => self.progress(step),
            Message::Sent(result) => self.sent(result),
            Message::Emailed(result) => self.emailed(result),
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
        if let Some((_, form)) = &self.typing {
            form.draw(frame, area);
        } else if let Some(dialog) = &self.send {
            draw::send(dialog, frame, area);
        } else if let Some(confirm) = &self.work.confirm {
            draw::confirm(confirm, frame, area);
        }
    }
}

/// What the line being typed asked for.
pub(crate) fn typed(outcome: LineOutcome) -> Option<String> {
    match outcome {
        LineOutcome::Submit(text) => Some(text),
        LineOutcome::Open | LineOutcome::Cancelled => None,
    }
}

#[cfg(test)]
mod edge_tests;
#[cfg(test)]
mod install_tests;
#[cfg(test)]
mod mail_tests;
#[cfg(test)]
mod mouse_tests;
#[cfg(test)]
mod send_tests;
#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod trash_tests;
#[cfg(test)]
mod view_tests;
#[cfg(test)]
mod work_disk_tests;
#[cfg(test)]
mod work_tests;
