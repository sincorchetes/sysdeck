//! The Logs panel's state and keys. Drawing is in [`crate::draw`].

use std::borrow::Cow;

use crossterm::event::{KeyCode, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, LineForm, PanelView, Scroll, Shortcut, ShortcutGroup};
use tokio::sync::mpsc;

mod boxes;
mod keys;
mod pages;
mod words;

pub(crate) use boxes::unit_name;
pub use words::{describe_level, describe_window};

use crate::{
    ID, draw,
    job::{self, Message, Request},
    model::{Entry, Filter, Trouble},
    picker::UnitPicker,
    range_box::RangeBox,
};

/// Requests that can wait for the job: a person asks for a few things at a time.
const QUEUED: usize = 8;
/// Most entries kept. Past it, the ones farthest from where the user is looking go.
pub const MOST_KEPT: usize = 5000;

/// What the panel is doing about the journal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Idle,
    Loading,
    Ready,
    Failed(Trouble),
}

/// The box that is open, and what it will set.
pub enum Asking {
    Unit(UnitPicker),
    Text(LineForm),
    Range(RangeBox),
    Export(LineForm),
}

pub struct LogsPanel {
    pub(crate) state: State,
    pub(crate) entries: Vec<Entry>,
    pub(crate) filter: Filter,
    /// The line the cursor is on, in `entries`.
    pub(crate) selected: usize,
    pub(crate) scroll: Scroll,
    pub(crate) follow: bool,
    /// The entry whose fields are shown, if one is open.
    pub(crate) detail: Option<Entry>,
    pub(crate) detail_scroll: Scroll,
    pub(crate) asking: Option<Asking>,
    /// What the last export said, and whether it went well.
    pub(crate) notice: Option<(String, bool)>,
    /// Nothing older is left to ask for, and a search that stopped early went back this far.
    pub(crate) exhausted: bool,
    pub(crate) searched_to: Option<u64>,
    /// An older page was asked for and has not come.
    pub(crate) loading_older: bool,
    /// Which request is current: what comes back with another number is dropped.
    pub(crate) generation: u64,
    requests: mpsc::Sender<Request>,
    /// The other end of `requests`, until the job takes it when the panel is first shown.
    pub(crate) waiting: Option<mpsc::Receiver<Request>>,
}

impl Default for LogsPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl LogsPanel {
    pub fn new() -> Self {
        let (requests, waiting) = mpsc::channel(QUEUED);
        Self {
            state: State::Idle,
            entries: vec![],
            filter: Filter::default(),
            selected: 0,
            scroll: Scroll::default(),
            follow: true,
            detail: None,
            detail_scroll: Scroll::default(),
            asking: None,
            notice: None,
            exhausted: false,
            searched_to: None,
            loading_older: false,
            generation: 0,
            requests,
            waiting: Some(waiting),
        }
    }

    /// Asks for the newest entries under the filter as it is now, forgetting what was shown.
    pub(crate) fn reload(&mut self) {
        self.generation += 1;
        self.state = State::Loading;
        self.entries.clear();
        self.selected = 0;
        self.scroll.reset();
        self.exhausted = false;
        self.searched_to = None;
        self.loading_older = false;
        let request = Request::Load {
            generation: self.generation,
            filter: self.filter.clone(),
            follow: self.follow,
        };
        if self.requests.try_send(request).is_err() {
            self.state = State::Failed(Trouble::Other(t!("busy").into_owned()));
        }
    }

    pub(super) fn step(&mut self, delta: isize) {
        let last = self.entries.len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(delta).min(last);
        if self.selected == 0 && delta < 0 {
            self.ask_older();
        }
    }

    /// Asks for what is older than the first entry, once, if there is any.
    pub(super) fn ask_older(&mut self) {
        if self.exhausted || self.loading_older || self.state != State::Ready {
            return;
        }
        let Some(first) = self.entries.first() else {
            return;
        };
        let request = Request::Older {
            generation: self.generation,
            filter: self.filter.clone(),
            before: first.position.clone(),
        };
        self.loading_older = self.requests.try_send(request).is_ok();
    }

    pub(super) fn set_follow(&mut self, on: bool) {
        self.follow = on;
        let _ = self.requests.try_send(Request::Follow(on));
        if on {
            self.selected = self.entries.len().saturating_sub(1);
        }
    }

    fn type_in_detail(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc | KeyCode::Char('q' | 'h') | KeyCode::Left | KeyCode::Enter => {
                self.detail = None;
                self.detail_scroll.reset();
            }
            code => {
                self.detail_scroll.handle_key(code);
            }
        }
    }
}

impl PanelView for LogsPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f0f6}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_logs"),
            vec![
                Shortcut::new("j/k PgUp/PgDn", t!("key_move")),
                Shortcut::new("Home/End", t!("key_ends")),
                Shortcut::new("Enter", t!("key_detail")),
                Shortcut::new("p", t!("key_priority")),
                Shortcut::new("u", t!("key_unit")),
                Shortcut::new("b", t!("key_boot")),
                Shortcut::new("s", t!("key_since")),
                Shortcut::new("d", t!("key_range")),
                Shortcut::new("e", t!("key_export")),
                Shortcut::new("/", t!("key_search")),
                Shortcut::new("f", t!("key_follow")),
                Shortcut::new("r", t!("key_refresh")),
            ],
        )]
    }

    /// The journal is only read once someone looks at the panel.
    fn on_open(&mut self) -> Vec<Job> {
        let Some(requests) = self.waiting.take() else {
            return vec![];
        };
        self.reload();
        vec![job::job(requests)]
    }

    fn open_unit_log(&mut self, unit: &str) -> Option<Vec<Job>> {
        self.show_unit(unit).map(|()| vec![])
    }

    /// While a box or the detail of an entry is open, every key is part of it.
    fn captures_text(&self) -> bool {
        self.asking.is_some() || self.detail.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if self.asking.is_some() {
            self.type_in_box(code);
            return vec![];
        }
        if self.detail.is_some() {
            self.type_in_detail(code);
            return vec![];
        }
        self.list_key(code);
        vec![]
    }

    fn wants_mouse(&self) -> bool {
        self.asking.is_none()
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) -> Vec<Job> {
        if self.detail.is_some() {
            return vec![];
        }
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
            Message::Page {
                generation,
                page,
                older,
            } if generation == self.generation => {
                self.take_page(page, older);
            }
            Message::Tail {
                generation,
                entries,
            } if generation == self.generation => {
                self.take_tail(entries);
            }
            Message::Trouble {
                generation,
                trouble,
            } if generation == self.generation => {
                self.loading_older = false;
                self.state = State::Failed(trouble);
            }
            Message::Units(units) => self.take_units(units),
            Message::Exported(result) => self.take_exported(result),
            // An answer to what was asked before the filter changed.
            _ => {}
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}

#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod unit_tests;
