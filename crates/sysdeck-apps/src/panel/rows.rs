//! Navigable rows of running transient units, favorites, and filtered `.desktop` applications.

use crossterm::event::KeyCode;
use sysdeck_core::favorite_app::FavoriteApp;

use super::AppsPanel;
use crate::{
    job::Request,
    model::{DesktopApp, RunningUnit, Snapshot},
};

const PAGE: isize = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Key {
    Running(String),
    CustomFav(String),
    PinnedFav(String),
    Catalog(String),
}

#[derive(Debug, Clone, Copy)]
pub enum Row<'a> {
    Running(&'a RunningUnit),
    CustomFav(&'a FavoriteApp),
    PinnedFav(&'a DesktopApp),
    Catalog(&'a DesktopApp),
}

impl Row<'_> {
    pub fn key(&self) -> Key {
        match self {
            Row::Running(u) => Key::Running(u.unit.clone()),
            Row::CustomFav(f) => Key::CustomFav(f.name.clone()),
            Row::PinnedFav(a) => Key::PinnedFav(a.desktop_id.clone()),
            Row::Catalog(a) => Key::Catalog(a.desktop_id.clone()),
        }
    }
}

pub fn rows<'a>(snapshot: &'a Snapshot, filter: &str) -> Vec<Row<'a>> {
    let q = filter.to_ascii_lowercase();
    let custom = snapshot.custom_favorites.iter().filter(|f| {
        q.is_empty()
            || f.name.to_ascii_lowercase().contains(&q)
            || f.program.to_ascii_lowercase().contains(&q)
    });
    let pinned = snapshot
        .pinned_catalog_apps()
        .into_iter()
        .filter(|a| a.matches_filter(filter));
    let catalog = snapshot.catalog.iter().filter(|a| a.matches_filter(filter));

    snapshot
        .running
        .iter()
        .map(Row::Running)
        .chain(custom.map(Row::CustomFav))
        .chain(pinned.map(Row::PinnedFav))
        .chain(catalog.map(Row::Catalog))
        .collect()
}

impl AppsPanel {
    /// The rows to show. The launcher leaves out the running units, and the applications that
    /// are already in the favorites above them.
    pub(crate) fn rows(&self) -> Vec<Row<'_>> {
        let Some(snapshot) = self.snapshot.as_ref() else {
            return vec![];
        };
        let all = rows(snapshot, &self.filter);
        if !self.compact {
            return all;
        }
        all.into_iter()
            .filter(|row| match row {
                Row::Running(_) => false,
                Row::Catalog(app) => !snapshot.is_pinned(&app.desktop_id),
                Row::CustomFav(_) | Row::PinnedFav(_) => true,
            })
            .collect()
    }

    pub(crate) fn cursor(&self) -> usize {
        let rows = self.rows();
        self.selected
            .as_ref()
            .and_then(|key| rows.iter().position(|r| &r.key() == key))
            .unwrap_or(0)
    }

    pub(crate) fn current(&self) -> Option<Row<'_>> {
        self.rows().get(self.cursor()).copied()
    }

    pub(super) fn step(&mut self, by: isize) {
        let rows = self.rows();
        let Some(last) = rows.len().checked_sub(1) else {
            return;
        };
        let at = self.cursor().saturating_add_signed(by).min(last);
        self.selected = rows.get(at).map(Row::key);
    }

    pub(super) fn press(&mut self, code: KeyCode) {
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(PAGE),
            KeyCode::PageUp => self.step(-PAGE),
            KeyCode::Home => self.step(isize::MIN / 2),
            KeyCode::End => self.step(isize::MAX / 2),
            KeyCode::Char('r') => {
                self.send(Request::Refresh);
            }
            KeyCode::Enter | KeyCode::Char('o') => self.launch_selected(),
            KeyCode::Char('g') => self.ask_gpu(),
            KeyCode::Char('f') => self.toggle_pin(),
            KeyCode::Char('n') => self.open_new_favorite(),
            KeyCode::Char('e') => self.open_edit_favorite(),
            KeyCode::Char('x') => self.ask_delete_favorite(),
            KeyCode::Char('t') => self.ask_stop_unit(),
            KeyCode::Char('l') => self.show_unit_log(),
            KeyCode::Char('c') => self.clear_failed_or_filter(),
            KeyCode::Char('/') => self.open_filter(),
            _ => {}
        }
    }
}
