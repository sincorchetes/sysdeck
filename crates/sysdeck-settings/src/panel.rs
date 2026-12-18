//! The Settings panel's state and keys. Drawing is in [`crate::draw`].

use std::borrow::Cow;

use crossterm::event::{KeyCode, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{
    Frame,
    layout::{Position, Rect},
};
use rust_i18n::t;
use sysdeck_core::config::{Config, Store};
use sysdeck_panel::{
    Focus, Job, PanelView, Scroll, Shortcut, ShortcutGroup, look,
    palette::{self, Profile},
};

use crate::{
    ID, Setup, draw,
    job::{self, Saved},
    model::{Change, Module, Row, next_profile},
};

/// Rows a page key moves.
const PAGE: usize = 10;

pub struct SettingsPanel {
    pub(crate) modules: Vec<Module>,
    pub(crate) config: Config,
    pub(crate) profile: Profile,
    pub(crate) ascii_icons: bool,
    store: Option<Store>,
    pub(crate) problem: Option<String>,
    pub(crate) cursor: usize,
    /// What the last change said, and whether it went well.
    pub(crate) notice: Option<(String, bool)>,
    pub(crate) scroll: Scroll,
    /// Where the lines were drawn, to tell what a click is on.
    pub(crate) area: Rect,
}

impl SettingsPanel {
    pub fn new(setup: Setup) -> Self {
        Self {
            modules: setup.modules,
            config: setup.config,
            profile: palette::profile(),
            ascii_icons: look::ascii_icons(),
            store: setup.store,
            problem: setup.problem,
            cursor: 0,
            notice: None,
            scroll: Scroll::default(),
            area: Rect::default(),
        }
    }

    pub(crate) fn rows(&self) -> Vec<Row> {
        Row::all(self.modules.len())
    }

    pub(crate) fn path(&self) -> Option<String> {
        self.store.as_ref().map(|s| s.path().display().to_string())
    }

    fn step(&mut self, delta: isize) {
        let last = self.rows().len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(delta).min(last);
    }

    /// Does what the row under the cursor is for. What can change at once does; the change
    /// is written to the file.
    fn activate(&mut self) -> Vec<Job> {
        let Some(row) = self.rows().get(self.cursor).copied() else {
            return vec![];
        };
        let change = match row {
            Row::Profile => {
                self.profile = next_profile(self.profile);
                palette::use_profile(self.profile);
                Change::Profile(self.profile)
            }
            Row::Icons => {
                self.ascii_icons = !self.ascii_icons;
                look::use_ascii_icons(self.ascii_icons);
                Change::AsciiIcons(self.ascii_icons)
            }
            Row::TrayPosition => Change::TrayPosition(self.config.bar_tray.position().next()),
            Row::TrayOverlay => Change::TrayOverlay(self.config.bar_tray.next_overlay()),
            Row::IndicatorsPlace => {
                Change::IndicatorsPlace(self.config.bar_indicators.place().next())
            }
            Row::Indicator(which) => Change::Indicator {
                which,
                on: !self.config.bar_indicators.is_on(which),
            },
            Row::Clipboard(row) => Change::Clipboard(row.next(&self.config.clipboard)),
            Row::Module(at) => {
                let id = self.modules[at].id.clone();
                let on = !self.config.is_enabled(&id);
                Change::Module { id, on }
            }
        };
        change.apply(&mut self.config);
        self.notice = Some(match row {
            Row::Module(_) => (t!("restart_needed").into_owned(), true),
            _ => (t!("working").into_owned(), true),
        });
        self.save(change)
    }

    fn save(&mut self, change: Change) -> Vec<Job> {
        match self.store.clone() {
            Some(store) => vec![job::save(store, change)],
            None => {
                self.notice = Some((t!("no_file").into_owned(), false));
                vec![]
            }
        }
    }

    fn click(&mut self, at: Position) -> Vec<Job> {
        if !self.area.contains(at) {
            return vec![];
        }
        let line = self.scroll.offset() + usize::from(at.y - self.area.y);
        match Row::at_line(line, self.modules.len()) {
            Some(row) => {
                self.cursor = self.rows().iter().position(|r| *r == row).unwrap_or(0);
                self.activate()
            }
            None => vec![],
        }
    }
}

impl PanelView for SettingsPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f013}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_settings"),
            vec![
                Shortcut::new("j/k", t!("key_select")),
                Shortcut::new("PgUp/PgDn", t!("key_page")),
                Shortcut::new("Home/End", t!("key_ends")),
                Shortcut::new("Enter/Space/l", t!("key_change")),
                Shortcut::new("Click", t!("key_click")),
            ],
        )]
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
            KeyCode::End => self.cursor = self.rows().len().saturating_sub(1),
            KeyCode::Enter | KeyCode::Right | KeyCode::Char(' ' | 'l') => return self.activate(),
            _ => {}
        }
        vec![]
    }

    fn wants_mouse(&self) -> bool {
        true
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) -> Vec<Job> {
        match mouse.kind {
            MouseEventKind::ScrollDown => self.step(1),
            MouseEventKind::ScrollUp => self.step(-1),
            MouseEventKind::Down(MouseButton::Left) => {
                return self.click(Position::new(mouse.column, mouse.row));
            }
            _ => {}
        }
        vec![]
    }

    fn apply(&mut self, message: sysdeck_panel::Message) {
        let Ok(saved) = message.downcast::<Saved>() else {
            return;
        };
        self.notice = Some(match saved.0 {
            Ok(()) => (t!("saved").into_owned(), true),
            Err(reason) => (t!("save_failed", error = reason).into_owned(), false),
        });
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}

#[cfg(test)]
mod tests;
