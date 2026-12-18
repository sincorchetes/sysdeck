//! The state and the keys of the panel. Drawing is in [`crate::draw`].

use std::borrow::Cow;

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_core::clipboard_settings::ClipboardSettings;
use sysdeck_panel::{Focus, Job, PanelView, Scroll, Shortcut, ShortcutGroup};

use crate::{
    ID,
    client::{Act, Answer, Snapshot},
    draw,
    job::ask,
};

/// Rows a page key moves.
const PAGE: usize = 10;

pub struct ClipboardPanel {
    pub(crate) settings: ClipboardSettings,
    /// What the service told last; `None` while it does not run (or was not asked yet).
    pub(crate) now: Option<Snapshot>,
    pub(crate) asked: bool,
    pub(crate) cursor: usize,
    /// What the last action said, and whether it went well.
    pub(crate) notice: Option<(String, bool)>,
    pub(crate) scroll: Scroll,
}

impl ClipboardPanel {
    pub fn new(settings: ClipboardSettings) -> Self {
        Self {
            settings,
            now: None,
            asked: false,
            cursor: 0,
            notice: None,
            scroll: Scroll::default(),
        }
    }

    fn len(&self) -> usize {
        self.now.as_ref().map_or(0, |now| now.rows.len())
    }

    fn step(&mut self, delta: isize) {
        let last = self.len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(delta).min(last);
    }

    /// The id of the entry under the cursor: what an action is pinned to.
    fn chosen(&self) -> Option<u64> {
        self.now.as_ref()?.rows.get(self.cursor).map(|row| row.0)
    }

    /// What a key asks of the history, if it asks anything. An entry is named by its id.
    pub(crate) fn wanted(&self, code: KeyCode) -> Option<Act> {
        match code {
            KeyCode::Char('r') => Some(Act::Refresh),
            KeyCode::Char('C') => Some(Act::Clear),
            KeyCode::Char('p') => {
                let paused = self.now.as_ref().is_some_and(|now| now.paused);
                Some(Act::Pause(!paused))
            }
            KeyCode::Enter => self.chosen().map(Act::Select),
            KeyCode::Char('d') => self.chosen().map(Act::Delete),
            _ => None,
        }
    }
}

impl PanelView for ClipboardPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f328}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_clipboard"),
            vec![
                Shortcut::new("j/k", t!("key_select")),
                Shortcut::new("PgUp/PgDn", t!("key_page")),
                Shortcut::new("Home/End", t!("key_ends")),
                Shortcut::new("Enter", t!("key_put")),
                Shortcut::new("d", t!("key_delete")),
                Shortcut::new("C", t!("key_clear")),
                Shortcut::new("p", t!("key_pause")),
                Shortcut::new("r", t!("key_refresh")),
            ],
        )]
    }

    fn on_open(&mut self) -> Vec<Job> {
        self.asked = true;
        vec![ask(Act::Refresh)]
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        self.notice = None;
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(PAGE as isize),
            KeyCode::PageUp => self.step(-(PAGE as isize)),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.len().saturating_sub(1),
            other => return self.wanted(other).map(ask).into_iter().collect(),
        }
        vec![]
    }

    fn apply(&mut self, message: sysdeck_panel::Message) {
        let Ok(answer) = message.downcast::<(Act, Answer)>() else {
            return;
        };
        let (act, Answer { done, now }) = *answer;
        self.notice = done.map(|ok| match (ok, act) {
            (false, _) => (t!("failed").into_owned(), false),
            (true, Act::Select(_)) => (t!("put_back").into_owned(), true),
            (true, Act::Delete(_)) => (t!("deleted").into_owned(), true),
            (true, Act::Clear) => (t!("cleared").into_owned(), true),
            (true, Act::Pause(true)) => (t!("paused").into_owned(), true),
            (true, Act::Pause(false)) => (t!("resumed").into_owned(), true),
            (true, Act::Refresh) => (String::new(), true),
        });
        self.now = now;
        self.cursor = self.cursor.min(self.len().saturating_sub(1));
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}

#[cfg(test)]
mod tests;
