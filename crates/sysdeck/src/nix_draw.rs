//! Draws the NixOS modal: a box over the middle of the screen with the lines of the
//! configuration, or why there are none, and a line that says how to copy and close it.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::Style,
    text::Line,
    widgets::{Block, BorderType, Borders, Paragraph},
};
use rust_i18n::t;
use sysdeck_panel::{Backdrop, palette};

use crate::nix_modal::NixModal;

const MAX_WIDTH: u16 = 100;
const MARGIN: u16 = 2;
const BORDER: u16 = 2;
const FOOTER: u16 = 1;

/// Draws the modal for the panel titled `title`, if it is open.
pub fn draw(frame: &mut Frame, title: &str, modal: &mut NixModal) {
    if !modal.is_open() {
        return;
    }
    let screen = frame.area();
    let lines: Vec<Line<'static>> = match modal.text() {
        Some(text) => text.lines().map(|l| Line::raw(l.to_owned())).collect(),
        None => vec![Line::styled(
            modal
                .note()
                .map_or_else(|| t!("nix_modal.none").into_owned(), str::to_owned),
            Style::new().fg(palette::muted()),
        )],
    };
    let width = MAX_WIDTH.min(screen.width.saturating_sub(MARGIN * 2));
    let wanted = u16::try_from(lines.len()).unwrap_or(u16::MAX) + BORDER + FOOTER;
    let height = wanted.min(screen.height.saturating_sub(MARGIN));
    let place = Rect {
        x: screen.x + (screen.width - width) / 2,
        y: screen.y + (screen.height - height) / 2,
        width,
        height,
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(palette::accent()))
        .title(format!(" {} ", t!("nix_modal.title", panel = title)))
        .style(Style::new().bg(palette::surface()).fg(palette::text()));
    let inner = block.inner(place);
    frame.render_widget(Backdrop, place);
    frame.render_widget(block, place);
    let [content, footer] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(FOOTER)]).areas(inner);
    modal.scroll_mut().show(frame, content, lines);
    let key = if modal.is_copied() {
        "nix_modal.copied"
    } else {
        "nix_modal.footer"
    };
    frame.render_widget(
        Paragraph::new(t!(key).into_owned()).style(Style::new().fg(palette::muted())),
        footer,
    );
}

#[cfg(test)]
mod tests;
