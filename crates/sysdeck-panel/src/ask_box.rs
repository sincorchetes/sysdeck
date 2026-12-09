//! The box over a panel that asks a question and waits for a yes: the question, wrapped to the
//! box, and below it the answers, which can be clicked.

use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    text::Line,
    widgets::{Block, Paragraph},
};
use rust_i18n::t;

use crate::{Backdrop, palette};

/// Draws the box in the middle of `area`, at most `max_width` wide, with `lines` as the
/// question. Answering is `y`, and any other key says no; the box offers both to click.
pub fn ask_box(frame: &mut Frame, area: Rect, max_width: u16, lines: &[String]) {
    ask_box_with(frame, area, max_width, lines, &t!("option_answers"));
}

/// The same box with its own words for the answers, a line of keys such as `y: keep · n: undo`.
pub fn ask_box_with(
    frame: &mut Frame,
    area: Rect,
    max_width: u16,
    lines: &[String],
    answers: &str,
) {
    draw(frame, area, max_width, None, lines, answers);
}

/// The same box with a title on its border.
pub fn ask_box_titled(
    frame: &mut Frame,
    area: Rect,
    max_width: u16,
    title: &str,
    lines: &[String],
) {
    draw(
        frame,
        area,
        max_width,
        Some(title),
        lines,
        &t!("option_answers"),
    );
}

fn draw(
    frame: &mut Frame,
    area: Rect,
    max_width: u16,
    title: Option<&str>,
    lines: &[String],
    answers: &str,
) {
    let width = max_width.min(area.width);
    let room = usize::from(width).saturating_sub(3).max(1);
    let mut body: Vec<Line<'static>> = lines
        .iter()
        .flat_map(|line| wrap(line, room))
        .map(|piece| Line::raw(format!(" {piece}")))
        .collect();
    body.push(Line::raw(""));
    let answers_row = body.len();
    body.push(Line::raw(""));
    let height = u16::try_from(body.len() + 2)
        .unwrap_or(u16::MAX)
        .min(area.height);
    let rect = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    let mut block = Block::bordered().border_style(Style::new().fg(palette::accent()));
    if let Some(title) = title {
        block = block.title(format!(" {title} "));
    }
    frame.render_widget(Backdrop, rect);
    frame.render_widget(Paragraph::new(body).block(block), rect);
    crate::box_line(frame, rect, answers_row, answers);
}

/// The text in lines of at most `room` characters, broken at spaces; a word longer than a line is
/// cut. An empty text is one empty line.
fn wrap(text: &str, room: usize) -> Vec<String> {
    let mut lines = vec![];
    let mut current = String::new();
    for word in text.split_whitespace() {
        let letters: Vec<char> = word.chars().collect();
        for chunk in letters.chunks(room) {
            let piece: String = chunk.iter().collect();
            if current.is_empty() {
                current = piece;
            } else if current.chars().count() + 1 + piece.chars().count() <= room {
                current.push(' ');
                current.push_str(&piece);
            } else {
                lines.push(std::mem::replace(&mut current, piece));
            }
        }
    }
    lines.push(current);
    lines
}

#[cfg(test)]
mod tests;
