//! The monitors, below the lights.

use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};
use rust_i18n::t;
use sysdeck_panel::palette;

use super::{form::side_label, model::Screen, state::Screens};

fn summary(screen: &Screen) -> String {
    let now = screen.now;
    if !now.on {
        return t!("off").into_owned();
    }
    let mut parts = vec![];
    parts.extend(screen.current.map(|m| m.label()));
    parts.extend(screen.current_scale.map(|s| format!("x{s}")));
    parts.extend(now.position.map(|(x, y)| format!("{x},{y}")));
    parts.extend(now.side.map(|side| side_label(&side)));
    parts.join("  ")
}

fn row(screen: &Screen, selected: bool) -> Line<'static> {
    let name = format!("  {:<10}{:<24.22}", screen.name, screen.label);
    let line = Line::from(vec![
        Span::styled(name, Style::new().fg(palette::text())),
        Span::styled(summary(screen), Style::new().fg(palette::muted())),
    ]);
    if selected {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    }
}

/// `selected` is the monitor under the cursor, if it is on one.
pub fn lines(screens: &Screens, selected: Option<usize>) -> Vec<Line<'static>> {
    let mut lines = vec![];
    if !screens.list.is_empty() {
        lines.push(Line::styled(
            t!("monitors_title").into_owned(),
            Style::new()
                .fg(palette::accent())
                .add_modifier(Modifier::BOLD),
        ));
        let rows = screens.list.iter().enumerate();
        lines.extend(rows.map(|(at, s)| row(s, selected == Some(at))));
    }
    if let Some(left) = screens.trial {
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            t!("trial", seconds = left).into_owned(),
            Style::new()
                .fg(palette::accent())
                .add_modifier(Modifier::BOLD),
        ));
    } else if let Some(notice) = &screens.notice {
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            notice.clone(),
            Style::new().fg(palette::muted()),
        ));
    }
    lines
}
