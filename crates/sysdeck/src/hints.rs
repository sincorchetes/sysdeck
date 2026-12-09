//! The help line as hints that can be clicked, and that wrap instead of being cut.
//!
//! A panel says its keys in one localized line (`j/k: select · Enter: open · x: delete`).
//! The shell reads it as pieces: each `key: what` is laid out on as many rows as it needs, and
//! a piece whose key is one key press (`x`, `Enter`, `Esc`) can be clicked, which sends that key
//! to whoever has the focus, exactly as if it had been typed.

use crossterm::event::KeyCode;
use ratatui::layout::Rect;

/// Between two hints on a row.
pub const SEPARATOR: &str = " · ";

/// What is drawn when some hints do not fit in the rows given.
pub const MORE: &str = "…";

/// The empty column before the first hint of a row.
const MARGIN: u16 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hint {
    /// As it is read: `x: delete`.
    pub label: String,
    /// The key it stands for, when clicking it can send one.
    pub key: Option<KeyCode>,
}

impl Hint {
    pub fn width(&self) -> u16 {
        u16::try_from(self.label.chars().count()).unwrap_or(u16::MAX)
    }

    /// The part to draw as the key, and the rest.
    pub fn split(&self) -> (&str, &str) {
        match self.label.find(": ") {
            Some(at) => self.label.split_at(at),
            None => ("", self.label.as_str()),
        }
    }
}

/// The key a label stands for, if it is one key press: `Enter`, `Esc`, `Space`, `Tab`,
/// `Backspace` or a single character. Of `Enter/l` it is the first; `j/k` and `↑/k ↓/j`
/// are two moves, not one thing to click, and `Ctrl+B m` is two presses.
pub fn key_of(label: &str) -> Option<KeyCode> {
    let first = label.split('/').next()?;
    match first {
        "Enter" => Some(KeyCode::Enter),
        "Esc" => Some(KeyCode::Esc),
        "Space" => Some(KeyCode::Char(' ')),
        "Tab" => Some(KeyCode::Tab),
        "Backspace" => Some(KeyCode::Backspace),
        _ if label == first => single(first),
        _ => None,
    }
}

fn single(text: &str) -> Option<KeyCode> {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if !c.is_whitespace() => Some(KeyCode::Char(c)),
        _ => None,
    }
}

/// The hints of a help line.
pub fn parse(help: &str) -> Vec<Hint> {
    help.split(SEPARATOR)
        .map(str::trim)
        .filter(|piece| !piece.is_empty())
        .map(|piece| Hint {
            key: piece.split_once(": ").and_then(|(key, _)| key_of(key)),
            label: piece.to_owned(),
        })
        .collect()
}

/// One hint on a row: which one, and the column it starts at.
pub type Placed = (usize, u16);

/// Lays the hints out in rows of `width` columns, at most `max_rows`, each row starting
/// with one column of margin. The second value says whether some did not fit.
pub fn flow(hints: &[Hint], width: u16, max_rows: u16) -> (Vec<Vec<Placed>>, bool) {
    let mut rows: Vec<Vec<Placed>> = vec![vec![]];
    let mut end = MARGIN;
    for (index, hint) in hints.iter().enumerate() {
        let wide = hint.width();
        let empty = rows.last().is_some_and(Vec::is_empty);
        let last_row = rows.len() >= usize::from(max_rows);
        // On the last row there must be room left for the sign that there is more.
        let room = if last_row && index + 1 < hints.len() {
            width.saturating_sub(MORE.chars().count() as u16 + 1)
        } else {
            width
        };
        let start = if empty {
            MARGIN
        } else {
            end + SEPARATOR.chars().count() as u16
        };
        if !empty && start + wide > room {
            if last_row {
                return (rows, true);
            }
            rows.push(vec![(index, MARGIN)]);
            end = MARGIN + wide;
        } else {
            rows.last_mut()
                .expect("there is always a row")
                .push((index, start));
            end = start + wide;
        }
    }
    (rows, false)
}

/// Where each clickable hint was drawn, in screen coordinates.
#[derive(Debug, Default, Clone)]
pub struct Hits {
    pub hints: Vec<(Rect, KeyCode)>,
    /// The module list, and how many of its first rows are scrolled out of view.
    pub sidebar: Rect,
    pub sidebar_offset: usize,
    /// The block of the selected panel.
    pub work: Rect,
}

fn contains(area: Rect, column: u16, row: u16) -> bool {
    column >= area.x && column < area.right() && row >= area.y && row < area.bottom()
}

impl Hits {
    pub fn hint_at(&self, column: u16, row: u16) -> Option<KeyCode> {
        self.hints
            .iter()
            .find(|(area, _)| contains(*area, column, row))
            .map(|(_, key)| *key)
    }

    /// The module under the pointer: its position in the list of panels.
    pub fn module_at(&self, column: u16, row: u16) -> Option<usize> {
        let inner = Rect {
            x: self.sidebar.x + 1,
            y: self.sidebar.y + 1,
            width: self.sidebar.width.saturating_sub(2),
            height: self.sidebar.height.saturating_sub(2),
        };
        contains(inner, column, row).then(|| self.sidebar_offset + usize::from(row - inner.y))
    }

    pub fn in_work(&self, column: u16, row: u16) -> bool {
        contains(self.work, column, row)
    }
}

#[cfg(test)]
mod tests;
