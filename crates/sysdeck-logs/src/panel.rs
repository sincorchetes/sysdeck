//! The Logs panel's state and keys. Drawing is in [`crate::draw`].

use std::borrow::Cow;

use crossterm::event::{KeyCode, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{
    Focus, Job, LineForm, LineOutcome, PAGE, PanelView, Scroll, Shortcut, ShortcutGroup,
};
use tokio::sync::mpsc;

use crate::{
    ID, draw,
    job::{self, Message, Request},
    model::{Boot, Entry, Filter, Level, Page, Trouble, Window},
    picker::{Picked, UnitPicker},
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

    fn step(&mut self, delta: isize) {
        let last = self.entries.len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(delta).min(last);
        if self.selected == 0 && delta < 0 {
            self.ask_older();
        }
    }

    /// Asks for what is older than the first entry, once, if there is any.
    fn ask_older(&mut self) {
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

    fn set_follow(&mut self, on: bool) {
        self.follow = on;
        let _ = self.requests.try_send(Request::Follow(on));
        if on {
            self.selected = self.entries.len().saturating_sub(1);
        }
    }

    /// Puts a page in: the first one replaces what is shown, an older one goes before it.
    fn take_page(&mut self, page: Page, older: bool) {
        if older {
            self.loading_older = false;
            let added = page.entries.len();
            self.entries.splice(0..0, page.entries);
            self.selected += added;
            // Far back in the past the newest entries go, and following with them: what comes
            // next would leave a gap.
            if self.entries.len() > MOST_KEPT {
                self.entries.truncate(MOST_KEPT);
                self.selected = self.selected.min(MOST_KEPT - 1);
                self.set_follow(false);
            }
        } else {
            self.entries = page.entries;
            self.selected = self.entries.len().saturating_sub(1);
        }
        self.exhausted = page.exhausted;
        self.searched_to = page.searched_to;
        self.state = State::Ready;
    }

    fn take_tail(&mut self, entries: Vec<Entry>) {
        let at_bottom = self.selected + 1 >= self.entries.len();
        self.entries.extend(entries);
        let extra = self.entries.len().saturating_sub(MOST_KEPT);
        if extra > 0 {
            self.entries.drain(0..extra);
            self.selected = self.selected.saturating_sub(extra);
        }
        if self.follow && at_bottom {
            self.selected = self.entries.len().saturating_sub(1);
        }
    }

    /// Opens the list of units, and asks the job which ones the journal has.
    fn open_units(&mut self) {
        self.asking = Some(Asking::Unit(UnitPicker::new(self.filter.unit.clone())));
        if self
            .requests
            .try_send(Request::Units(self.filter.clone()))
            .is_err()
        {
            // Without the list the unit can still be typed.
            self.take_units(vec![]);
        }
    }

    fn take_units(&mut self, units: Vec<String>) {
        if let Some(Asking::Unit(picker)) = self.asking.as_mut() {
            picker.fill(units);
        }
    }

    fn open_search(&mut self) {
        let text = self.filter.text.clone().unwrap_or_default();
        self.asking = Some(Asking::Text(
            LineForm::new(t!("search_title"), t!("search_question")).prefilled(&text),
        ));
    }

    /// A key while a box is open. An empty answer clears the filter it is for.
    fn type_in_box(&mut self, code: KeyCode) {
        match self.asking.as_mut() {
            Some(Asking::Unit(picker)) => match picker.handle_key(code) {
                Picked::Open => {}
                Picked::Cancelled => self.asking = None,
                Picked::Chosen(unit) => {
                    self.asking = None;
                    self.filter.unit = unit.filter(|u| unit_name(u));
                    self.reload();
                }
            },
            Some(Asking::Text(form)) => match form.handle_key(code) {
                LineOutcome::Open => {}
                LineOutcome::Cancelled => self.asking = None,
                LineOutcome::Submit(text) => {
                    self.asking = None;
                    self.filter.text = Some(text).filter(|t| t != "-");
                    self.reload();
                }
            },
            None => {}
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

/// A unit name is plain characters: it is only ever put in a query, but it is checked anyway.
pub(crate) fn unit_name(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 128
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '@' | ':' | '\\'))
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
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(isize::try_from(PAGE).unwrap_or(10)),
            KeyCode::PageUp => self.step(-isize::try_from(PAGE).unwrap_or(10)),
            KeyCode::Home | KeyCode::Char('g') => {
                self.selected = 0;
                self.ask_older();
            }
            KeyCode::End | KeyCode::Char('G') => {
                self.selected = self.entries.len().saturating_sub(1)
            }
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') => {
                self.detail = self.entries.get(self.selected).cloned();
            }
            KeyCode::Char('p') => {
                self.filter.level = self.filter.level.next();
                self.reload();
            }
            KeyCode::Char('b') => {
                self.filter.boot = match self.filter.boot {
                    Boot::Current => Boot::All,
                    Boot::All => Boot::Current,
                };
                self.reload();
            }
            KeyCode::Char('s') => {
                self.filter.window = self.filter.window.next();
                self.reload();
            }
            KeyCode::Char('u') => self.open_units(),
            KeyCode::Char('/') => self.open_search(),
            KeyCode::Char('f') => self.set_follow(!self.follow),
            KeyCode::Char('r') => self.reload(),
            _ => {}
        }
        // Moving up while following stops following: the user is reading, not watching.
        if self.follow
            && self.selected + 1 < self.entries.len()
            && matches!(
                code,
                KeyCode::Up
                    | KeyCode::Char('k')
                    | KeyCode::PageUp
                    | KeyCode::Home
                    | KeyCode::Char('g')
            )
        {
            self.follow = false;
            let _ = self.requests.try_send(Request::Follow(false));
        }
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
            // An answer to what was asked before the filter changed.
            _ => {}
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}

/// How the filter is told to the user, for the header.
pub fn describe_level(level: Level) -> String {
    match level {
        Level::All => t!("level_all"),
        Level::Error => t!("level_error"),
        Level::Warning => t!("level_warning"),
        Level::Notice => t!("level_notice"),
        Level::Info => t!("level_info"),
    }
    .into_owned()
}

pub fn describe_window(window: Window) -> String {
    match window {
        Window::Hour => t!("window_hour"),
        Window::Day => t!("window_day"),
        Window::Week => t!("window_week"),
        Window::Forever => t!("window_forever"),
    }
    .into_owned()
}

#[cfg(test)]
mod tests;
