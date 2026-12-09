//! The box over the panel where a line is typed.

use crate::Backdrop;
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::Line,
    widgets::{Block, Paragraph},
};
use rust_i18n::t;

use crate::{line_form::LineForm, palette};

const WIDTH: u16 = 72;
const HEIGHT: u16 = 7;
/// The line of the box that says the keys: after the question, a gap, the text and a gap.
const HINT_ROW: usize = 4;

pub(crate) fn draw(form: &LineForm, frame: &mut Frame, area: Rect) {
    let width = WIDTH.min(area.width);
    let height = HEIGHT.min(area.height);
    let rect = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    let block = Block::bordered()
        .title(format!(" {} ", form.title))
        .border_style(Style::new().fg(palette::accent()));
    frame.render_widget(Backdrop, rect);
    frame.render_widget(Paragraph::new(body(form, width)).block(block), rect);
    // The text is typed here, so there is no row to point at, only the keys below.
    crate::box_line(frame, rect, HINT_ROW, &t!("line_hint"));
}

fn body(form: &LineForm, width: u16) -> Vec<Line<'static>> {
    // Show the end of what is typed, which is where the typing is.
    let room = usize::from(width).saturating_sub(8);
    let skip = form.text.chars().count().saturating_sub(room);
    let shown: String = form.text.chars().skip(skip).collect();
    vec![
        Line::styled(
            format!(" {}", form.question),
            Style::new().fg(palette::text()),
        ),
        Line::raw(""),
        Line::styled(
            format!("  > {shown}_"),
            Style::new()
                .fg(palette::accent())
                .add_modifier(Modifier::BOLD),
        ),
        Line::raw(""),
        Line::styled(
            format!(" {}", t!("line_hint")),
            Style::new().fg(palette::muted()),
        ),
    ]
}

#[cfg(test)]
mod tests;
