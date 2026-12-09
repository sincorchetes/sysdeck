//! Draws a line of hints: each where [`crate::hints::flow`] placed it, the key of the ones that
//! can be clicked in the accent color, and each of those told to [`crate::click`].

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use crate::{
    click, hints,
    hints::{Hint, MORE, Placed, SEPARATOR},
    palette,
};

/// Draws the rows in `area`, and says to [`click`] where each clickable hint is.
pub fn draw(frame: &mut Frame, area: Rect, hints: &[Hint], rows: &[Vec<Placed>], more: bool) {
    let muted = Style::new().fg(palette::muted());
    for (offset, row) in rows.iter().enumerate() {
        let y = area.y + offset as u16;
        for (position, (index, x)) in row.iter().enumerate() {
            if position > 0 {
                let at = *x - SEPARATOR.chars().count() as u16;
                put(frame, area, at, y, SEPARATOR, muted);
            }
            let hint = &hints[*index];
            if let (Some(rect), Some(key)) = (put_hint(frame, area, *x, y, hint), hint.key) {
                click::add(rect, [key]);
            }
        }
        if more && offset + 1 == rows.len() {
            let end = row.last().map_or(0, |(i, x)| x + hints[*i].width());
            put(frame, area, end + 1, y, MORE, muted);
        }
    }
}

/// Draws `text`, a line of keys, on the first row of `area`, as hints that can be clicked.
/// What does not fit is left out with a sign.
pub fn line(frame: &mut Frame, area: Rect, text: &str) {
    blank(frame, Rect { height: 1, ..area });
    let read = hints::parse(text);
    let (rows, more) = hints::flow(&read, area.width, 1);
    draw(frame, Rect { height: 1, ..area }, &read, &rows, more);
}

/// Empties the cells of `area`, keeping their colors, so what was written there before (the same
/// line of keys, a column to the left) does not show through.
fn blank(frame: &mut Frame, area: Rect) {
    let buffer = frame.buffer_mut();
    for x in area.x..area.right() {
        if let Some(cell) = buffer.cell_mut((x, area.y)) {
            cell.set_symbol(" ");
        }
    }
}

/// Draws `text`, a line of keys, over line `row` (counted from 0) inside the bordered box at
/// `rect`, as hints that can be clicked. Nothing is drawn when the box is too short to have it.
pub fn box_line(frame: &mut Frame, rect: Rect, row: usize, text: &str) {
    let inside = Rect {
        x: rect.x + 1,
        y: rect.y + 1,
        width: rect.width.saturating_sub(2),
        height: rect.height.saturating_sub(2),
    };
    let Ok(row) = u16::try_from(row) else {
        return;
    };
    if row < inside.height {
        line(
            frame,
            Rect {
                y: inside.y + row,
                ..inside
            },
            text,
        );
    }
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
