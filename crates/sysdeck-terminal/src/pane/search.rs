//! The search of a pane: the keys that drive it and the line that shows it.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{buffer::Buffer, layout::Rect, style::Style};
use rust_i18n::t;
use sysdeck_panel::palette;

use super::{Live, Pane, State};
use crate::search::Search;

impl Pane {
    /// Starts looking for text in the history. Nothing runs to look in if the program ended.
    pub fn start_search(&mut self) {
        if let State::Live(live) = &mut self.state {
            live.search.get_or_insert_with(Search::default);
        }
    }

    pub fn is_searching(&self) -> bool {
        matches!(&self.state, State::Live(live) if live.search.is_some())
    }

    /// A key while searching: it is for the search and never for the program. Escape ends it;
    /// the view stays where it is.
    pub fn search_key(&mut self, key: KeyEvent) {
        let State::Live(live) = &mut self.state else {
            return;
        };
        let Some(search) = &mut live.search else {
            return;
        };
        let typed = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        match key.code {
            KeyCode::Esc => live.search = None,
            KeyCode::Enter | KeyCode::Up => search.older(&mut live.screen),
            KeyCode::Down => search.newer(&mut live.screen),
            KeyCode::Backspace => search.pop(&mut live.screen),
            KeyCode::Char(c) if typed => search.push(c, &mut live.screen),
            _ => {}
        }
    }
}

/// What the search adds to the picture of the screen: its matches, and its line over the last
/// row of the pane.
pub(super) fn draw(live: &mut Live, buffer: &mut Buffer, area: Rect) {
    let Some(search) = &mut live.search else {
        return;
    };
    search.refresh(&mut live.screen);
    let top = live.screen.top_line();
    search.paint(buffer, area, live.screen.size(), top);
    if area.height == 0 || area.width == 0 {
        return;
    }
    let row = Rect {
        y: area.y.saturating_add(area.height).saturating_sub(1),
        height: 1,
        ..area
    };
    buffer.set_style(row, Style::new().bg(palette::surface()).fg(palette::text()));
    let prompt = format!("/{}", search.query());
    buffer.set_stringn(
        row.x,
        row.y,
        &prompt,
        usize::from(row.width),
        Style::new().fg(palette::accent()),
    );
    let status = status(search);
    let room = usize::from(row.width).saturating_sub(prompt.chars().count().saturating_add(2));
    let width = status.chars().count();
    if width > 0 && width <= room {
        let x = row
            .right()
            .saturating_sub(u16::try_from(width).unwrap_or(0));
        buffer.set_string(x, row.y, &status, Style::new().fg(palette::muted()));
    }
}

/// How many matches there are and which one is shown, or that there are none.
fn status(search: &Search) -> String {
    match search.position() {
        Some(position) => format!("{position}/{}", search.count()),
        None if search.query().is_empty() => String::new(),
        None => t!("search_none").to_string(),
    }
}
