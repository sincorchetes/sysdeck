//! Draws the help line: the hints where [`crate::hints::flow`] placed them, the key of each
//! one that can be clicked in the accent color.

use crossterm::event::KeyCode;
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use sysdeck_panel::palette;

use crate::hints::{Hint, MORE, Placed, SEPARATOR};

/// Draws the rows in `area` and returns where each clickable hint is.
pub fn draw(
    frame: &mut Frame,
    area: Rect,
    hints: &[Hint],
    rows: &[Vec<Placed>],
    more: bool,
) -> Vec<(Rect, KeyCode)> {
    let muted = Style::new().fg(palette::muted());
    let mut hits = Vec::new();
    for (offset, row) in rows.iter().enumerate() {
        let y = area.y + offset as u16;
        for (position, (index, x)) in row.iter().enumerate() {
            if position > 0 {
                put(
                    frame,
                    area,
                    *x - SEPARATOR.chars().count() as u16,
                    y,
                    SEPARATOR,
                    muted,
                );
            }
            let hint = &hints[*index];
            let shown = put_hint(frame, area, *x, y, hint);
            if let (Some(key), Some(rect)) = (hint.key, shown) {
                hits.push((rect, key));
            }
        }
        if more && offset + 1 == rows.len() {
            let end = row.last().map_or(0, |(i, x)| x + hints[*i].width());
            put(frame, area, end + 1, y, MORE, muted);
        }
    }
    hits
}

/// Draws one hint, clipped to the area, and says where it went.
fn put_hint(frame: &mut Frame, area: Rect, x: u16, y: u16, hint: &Hint) -> Option<Rect> {
    let rect = clip(area, x, y, hint.width())?;
    let (key, rest) = hint.split();
    let key_style = if hint.key.is_some() {
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(palette::muted())
    };
    let line = Line::from(vec![
        Span::styled(key.to_owned(), key_style),
        Span::styled(rest.to_owned(), Style::new().fg(palette::muted())),
    ]);
    frame.render_widget(Paragraph::new(line), rect);
    Some(rect)
}

fn put(frame: &mut Frame, area: Rect, x: u16, y: u16, text: &str, style: Style) {
    let width = text.chars().count() as u16;
    if let Some(rect) = clip(area, x, y, width) {
        frame.render_widget(Paragraph::new(text.to_owned()).style(style), rect);
    }
}

/// The part of a piece of text `width` wide that is inside `area`: `x` counts from the left
/// of the area, `y` is a row of the screen.
fn clip(area: Rect, x: u16, y: u16, width: u16) -> Option<Rect> {
    let left = area.x.checked_add(x)?;
    if left >= area.right() || y >= area.bottom() {
        return None;
    }
    Some(Rect::new(left, y, width.min(area.right() - left), 1))
}

#[cfg(test)]
mod tests;
