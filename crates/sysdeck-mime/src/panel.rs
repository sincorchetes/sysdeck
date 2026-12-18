//! The state of the panel and what the shell asks of it. The keys are in [`crate::keys`] and
//! drawing is in [`crate::draw`].

use std::borrow::Cow;

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_mimeapps::Dirs;
use sysdeck_panel::{Focus, Job, PanelView, Scroll, Shortcut, ShortcutGroup};

use crate::{
    ID,
    job::ask,
    load::{Loaded, Row, Unusable},
    picker::Picker,
    text::{MOST, clean},
    work::{Op, Outcome, Reply, Request},
};

pub struct MimePanel {
    /// `None` when there is no home folder to find the files by.
    pub(crate) dirs: Option<Dirs>,
    /// What the files said last; `None` until the first answer.
    pub(crate) now: Option<Result<Loaded, Unusable>>,
    /// The text of the filter being typed, and the one that is applied.
    pub(crate) draft: String,
    pub(crate) filter: String,
    pub(crate) typing: bool,
    /// The places in `now`'s rows that the filter lets through.
    pub(crate) visible: Vec<usize>,
    pub(crate) cursor: usize,
    pub(crate) picker: Option<Picker>,
    /// What the last write said, and whether it went well.
    pub(crate) notice: Option<(String, bool)>,
    pub(crate) scroll: Scroll,
}

impl MimePanel {
    pub fn new(dirs: Option<Dirs>) -> Self {
        Self {
            dirs,
            now: None,
            draft: String::new(),
            filter: String::new(),
            typing: false,
            visible: Vec::new(),
            cursor: 0,
            picker: None,
            notice: None,
            scroll: Scroll::default(),
        }
    }

    pub(crate) fn loaded(&self) -> Option<&Loaded> {
        self.now.as_ref()?.as_ref().ok()
    }

    /// The row under the cursor.
    pub(crate) fn current(&self) -> Option<&Row> {
        let place = *self.visible.get(self.cursor)?;
        self.loaded()?.rows.get(place)
    }

    pub(crate) fn reload(&self) -> Vec<Job> {
        self.dirs
            .iter()
            .map(|dirs| ask(dirs.clone(), Request::Reload))
            .collect()
    }

    /// Works out again which rows the filter lets through, keeping the cursor on `name` if it
    /// is still there.
    pub(crate) fn refilter(&mut self, name: Option<String>) {
        let needle = self.filter.to_lowercase();
        let found: Vec<usize> = self.loaded().map_or_else(Vec::new, |loaded| {
            let rows = loaded.rows.iter().enumerate();
            let kept = rows.filter(|(_, row)| matches(row, &needle));
            kept.map(|(place, _)| place).collect()
        });
        self.visible = found;
        let at = name.and_then(|name| {
            let rows = &self.loaded()?.rows;
            self.visible.iter().position(|&p| rows[p].name == name)
        });
        self.cursor = at.unwrap_or(self.cursor);
        self.cursor = self.cursor.min(self.visible.len().saturating_sub(1));
    }

    fn told(outcome: Outcome) -> (String, bool) {
        match outcome {
            Outcome::Done(op) => (done_text(op), true),
            Outcome::Changed => (t!("changed").into_owned(), false),
            Outcome::Failed(why) => (t!("failed", why = clean(&why, MOST)).into_owned(), false),
        }
    }
}

fn done_text(op: Op) -> String {
    match op {
        Op::SetDefault => t!("did_set"),
        Op::UnsetDefault => t!("did_unset"),
        Op::Add => t!("did_add"),
        Op::Remove => t!("did_remove"),
    }
    .into_owned()
}

/// Whether the filter (already lowercase) is in the type, its description or its application.
fn matches(row: &Row, needle: &str) -> bool {
    let has = |text: &str| text.to_lowercase().contains(needle);
    needle.is_empty()
        || has(&row.name)
        || has(&row.description)
        || row.default.as_deref().is_some_and(has)
}

impl PanelView for MimePanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f15b}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![
            ShortcutGroup::new(
                t!("keys_types"),
                vec![
                    Shortcut::new("j/k", t!("key_select")),
                    Shortcut::new("PgUp/PgDn", t!("key_page")),
                    Shortcut::new("Home/End", t!("key_ends")),
                    Shortcut::new("/", t!("key_filter")),
                    Shortcut::new("Enter", t!("key_default")),
                    Shortcut::new("x", t!("key_unset")),
                    Shortcut::new("a", t!("key_add")),
                    Shortcut::new("d", t!("key_remove")),
                    Shortcut::new("r", t!("key_reload")),
                ],
            ),
            ShortcutGroup::new(
                t!("keys_filter"),
                vec![
                    Shortcut::new("Enter", t!("key_apply")),
                    Shortcut::new("Esc", t!("key_clear")),
                ],
            ),
            ShortcutGroup::new(
                t!("keys_picker"),
                vec![
                    Shortcut::new("j/k", t!("key_choose")),
                    Shortcut::new("Enter", t!("key_confirm")),
                    Shortcut::new("Esc", t!("key_cancel")),
                ],
            ),
        ]
    }

    fn on_open(&mut self) -> Vec<Job> {
        self.reload()
    }

    fn captures_text(&self) -> bool {
        self.typing || self.picker.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        self.notice = None;
        self.key(code)
    }

    fn apply(&mut self, message: sysdeck_panel::Message) {
        let Ok(reply) = message.downcast::<Reply>() else {
            return;
        };
        let Reply { outcome, now } = *reply;
        if let Some(outcome) = outcome {
            self.notice = Some(Self::told(outcome));
        }
        let name = self.current().map(|row| row.name.clone());
        self.now = Some(now);
        self.refilter(name);
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        crate::draw::draw(self, frame, area);
    }
}

#[cfg(test)]
mod tests;
