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

/// Whether the bar is drawn at all: not with a single tab, or too little room.
fn is_drawn(titles: &[Option<String>], area: Rect) -> bool {
    titles.len() >= 2 && area.height >= 2
}

/// The tab whose label is at `column` of a bar that was drawn on the first row of
/// `area`, if the click is on that row.
pub fn tab_at(titles: &[Option<String>], area: Rect, column: u16, row: u16) -> Option<usize> {
    if !is_drawn(titles, area) || row != area.y {
        return None;
    }
    let mut start = area.x;
    for (index, title) in titles.iter().enumerate() {
        let width = u16::try_from(Span::raw(label(index, title.as_deref())).width()).ok()?;
        let end = start.saturating_add(width);
        if (start..end).contains(&column) {
            return Some(index);
        }
        start = end;
    }
    None
}

/// Draws the bar on the first row of `area`, with the tab at `active` marked, and
/// returns what is left below it. With a single tab, or too little room, it draws
/// nothing and the whole `area` is left.
pub fn draw(frame: &mut Frame, area: Rect, titles: &[Option<String>], active: usize) -> Rect {
    if !is_drawn(titles, area) {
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
