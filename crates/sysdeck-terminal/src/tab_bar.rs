//! The row that names the tabs when there is more than one.

use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    text::{Line, Span},
};
use sysdeck_panel::palette;

/// The number of a tab, and its name if it has one.
fn label(index: usize, title: Option<&str>) -> String {
    match title {
        Some(title) => format!(" {} {title} ", index + 1),
        None => format!(" {} ", index + 1),
    }
}

/// Draws the bar on the first row of `area`, with the tab at `active` marked, and
/// returns what is left below it. With a single tab, or too little room, it draws
/// nothing and the whole `area` is left.
pub fn draw(frame: &mut Frame, area: Rect, titles: &[Option<String>], active: usize) -> Rect {
    if titles.len() < 2 || area.height < 2 {
        return area;
    }
    let spans: Vec<Span> = titles
        .iter()
        .enumerate()
        .map(|(i, title)| {
            let style = if i == active {
                Style::new().bg(palette::surface()).fg(palette::accent())
            } else {
                Style::new().fg(palette::muted())
            };
            Span::styled(label(i, title.as_deref()), style)
        })
        .collect();
    frame.render_widget(Line::from(spans), area);
    Rect {
        y: area.y + 1,
        height: area.height - 1,
        ..area
    }
}
