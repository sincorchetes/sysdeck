//! Draws the help modal: a box over the middle of the screen with the keys of the selected
//! panel and of the shell, grouped, and a line that says how to scroll and close it.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::Line,
    widgets::{Block, BorderType, Borders, Paragraph},
};
use rust_i18n::t;
use sysdeck_panel::Backdrop;
use sysdeck_panel::{ShortcutGroup, palette};

use crate::help::HelpModal;

/// Wider than this the lines would be harder to read, not easier.
const MAX_WIDTH: u16 = 100;
/// Space left between the box and the edges of the screen.
const MARGIN: u16 = 2;
const BORDER: u16 = 2;
/// The footer line inside the box.
const FOOTER: u16 = 1;
/// The most the column of keys takes; longer keys push the words, they do not cut them.
const KEYS_MAX: usize = 24;

/// Draws the modal for the panel titled `title`, if it is open.
pub fn draw(frame: &mut Frame, title: &str, groups: &[ShortcutGroup], modal: &mut HelpModal) {
    if !modal.is_open() {
        return;
    }
    let screen = frame.area();
    let lines = lines(groups);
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
        .title(format!(" {} ", t!("help_modal.title", panel = title)))
        .style(Style::new().bg(palette::surface()).fg(palette::text()));
    let inner = block.inner(place);
    frame.render_widget(Backdrop, place);
    frame.render_widget(block, place);
    let [content, footer] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(FOOTER)]).areas(inner);
    modal.scroll_mut().show(frame, content, lines);
    frame.render_widget(
        Paragraph::new(t!("help_modal.footer").into_owned())
            .style(Style::new().fg(palette::muted())),
        footer,
    );
}

/// One line for the title of each group and one for each key, with the words lined up.
fn lines(groups: &[ShortcutGroup]) -> Vec<Line<'static>> {
    let keys_width = groups
        .iter()
        .flat_map(|group| &group.shortcuts)
        .map(|shortcut| shortcut.keys.chars().count())
        .max()
        .unwrap_or(0)
        .min(KEYS_MAX);
    let title = Style::new()
        .fg(palette::accent())
        .add_modifier(Modifier::BOLD);
    let keys = Style::new().add_modifier(Modifier::BOLD);
    let mut lines = vec![];
    for (at, group) in groups.iter().enumerate() {
        if at > 0 {
            lines.push(Line::default());
        }
        lines.push(Line::styled(format!(" {}", group.title), title));
        for shortcut in &group.shortcuts {
            lines.push(Line::from(vec![
                ratatui::text::Span::styled(format!("   {:<keys_width$}  ", shortcut.keys), keys),
                ratatui::text::Span::raw(shortcut.what.clone()),
            ]));
        }
    }
    lines
}

#[cfg(test)]
mod tests;
