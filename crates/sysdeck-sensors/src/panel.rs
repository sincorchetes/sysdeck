//! The Sensors panel's state and keys. Drawing is in [`crate::draw`].

use std::{borrow::Cow, sync::Arc};

use crossterm::event::{KeyCode, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, PanelView, Scroll, Shortcut, ShortcutGroup};

use crate::{
    ID, draw,
    history::History,
    job::{self, Message},
    model::{Kind, Sensor, Snapshot},
    sysfs::{Source, Sysfs},
};

/// Rows a page key moves.
const PAGE: isize = 10;

pub struct SensorsPanel {
    source: Arc<dyn Source>,
    started: bool,
    pub(crate) snapshot: Option<Snapshot>,
    pub(crate) history: History,
    /// Only the sensors of this kind are shown, when set.
    pub(crate) filter: Option<Kind>,
    /// The sensor the cursor is on, by its id, so that it stays on it as the readings come.
    selected: Option<String>,
    /// Readings that come while paused are dropped, so the graphs stand still.
    pub(crate) paused: bool,
    pub(crate) scroll: Scroll,
}

impl Default for SensorsPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl SensorsPanel {
    pub fn new() -> Self {
        Self::reading(Arc::new(Sysfs::default()))
    }

    pub(crate) fn reading(source: Arc<dyn Source>) -> Self {
        Self {
            source,
            started: false,
            snapshot: None,
            history: History::default(),
            filter: None,
            selected: None,
            paused: false,
            scroll: Scroll::default(),
        }
    }

    pub(crate) fn visible(&self) -> Vec<&Sensor> {
        self.snapshot.as_ref().map_or(vec![], |s| {
            s.sensors
                .iter()
                .filter(|x| self.filter.is_none_or(|k| k == x.kind))
                .collect()
        })
    }

    pub(crate) fn cursor(&self) -> usize {
        let chosen = self.selected.as_deref();
        self.visible()
            .iter()
            .position(|s| Some(s.id.as_str()) == chosen)
            .unwrap_or(0)
    }

    pub(crate) fn current(&self) -> Option<&Sensor> {
        self.visible().get(self.cursor()).copied()
    }

    fn step(&mut self, delta: isize) {
        let ids: Vec<String> = self.visible().iter().map(|s| s.id.clone()).collect();
        if ids.is_empty() {
            return;
        }
        let to = self
            .cursor()
            .saturating_add_signed(delta)
            .min(ids.len() - 1);
        self.selected = Some(ids[to].clone());
    }

    /// The next kind to show, going round and ending with all of them.
    fn next_filter(&mut self) {
        let at = self
            .filter
            .and_then(|k| Kind::ALL.iter().position(|x| *x == k));
        self.filter = match at {
            None if self.filter.is_none() => Some(Kind::ALL[0]),
            Some(i) if i + 1 < Kind::ALL.len() => Some(Kind::ALL[i + 1]),
            _ => None,
        };
    }
}

impl PanelView for SensorsPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f2c9}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_sensors"),
            vec![
                Shortcut::new("j/k", t!("key_select")),
                Shortcut::new("PgUp/PgDn", t!("key_page")),
                Shortcut::new("f", t!("key_filter")),
                Shortcut::new("p", t!("key_pause")),
            ],
        )]
    }

    /// Nothing is read until someone looks at the panel.
    fn on_open(&mut self) -> Vec<Job> {
        if std::mem::replace(&mut self.started, true) {
            return vec![];
        }
        vec![job::job(Arc::clone(&self.source))]
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(PAGE),
            KeyCode::PageUp => self.step(-PAGE),
            KeyCode::Home => self.step(isize::MIN / 2),
            KeyCode::End => self.step(isize::MAX / 2),
            KeyCode::Char('f') => self.next_filter(),
            KeyCode::Char('p') => self.paused = !self.paused,
            _ => {}
        }
        vec![]
    }

    fn wants_mouse(&self) -> bool {
        true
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
        let Message::Snapshot(snapshot) = *message;
        if !self.paused {
            self.history.push(&snapshot);
            self.snapshot = Some(snapshot);
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}

#[cfg(test)]
mod tests;
