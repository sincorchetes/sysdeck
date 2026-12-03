//! The box that asks for a yes before something is sent to the trash.

use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    text::Line,
    widgets::{Block, Paragraph, Wrap},
};
use rust_i18n::t;
use sysdeck_panel::Backdrop;
use sysdeck_panel::palette;

use super::sanitize;
use crate::panel::Confirm;

const WIDTH: u16 = 64;
const HEIGHT: u16 = 7;

pub(crate) fn confirm(confirm: &Confirm, frame: &mut Frame, area: Rect) {
    let width = WIDTH.min(area.width);
    let height = HEIGHT.min(area.height);
    let rect = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    let block = Block::bordered()
        .title(format!(" {} ", t!("trash_title")))
        .border_style(Style::new().fg(palette::warn()));
    let body = vec![
        Line::styled(
            format!(" {}", sanitize(&confirm.question)),
            Style::new().fg(palette::text()),
        ),
        Line::raw(""),
        Line::styled(
            format!(" {}", t!("confirm_hint")),
            Style::new().fg(palette::muted()),
        ),
    ];
    frame.render_widget(Backdrop, rect);
    frame.render_widget(
        Paragraph::new(body).wrap(Wrap { trim: false }).block(block),
        rect,
    );
}
