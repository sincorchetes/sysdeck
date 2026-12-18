//! Drawing the panel: the state of the history, the entries, and a line for the last action.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_panel::palette;

use crate::panel::ClipboardPanel;

/// The most characters of a label that are drawn: what the service says is not trusted.
const MOST_LABEL: usize = 200;

pub fn draw(panel: &mut ClipboardPanel, frame: &mut Frame, area: Rect) {
    let [head, body, foot] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(header(panel)), head);
    panel.scroll.reveal(panel.cursor, usize::from(body.height));
    let lines = lines(panel);
    panel.scroll.show(frame, body, lines);
    frame.render_widget(Paragraph::new(footer(panel)), foot);
}

fn header(panel: &ClipboardPanel) -> Vec<Line<'static>> {
    let state = match &panel.now {
        Some(now) if now.paused => Line::styled(
            format!(" {}", t!("state_paused")),
            Style::new().fg(palette::warn()),
        ),
        Some(_) => Line::styled(
            format!(" {}", t!("state_running")),
            Style::new().fg(palette::good()),
        ),
        None => Line::raw(""),
    };
    let settings = &panel.settings;
    let images = if settings.images() {
        t!("images_on")
    } else {
        t!("images_off")
    };
    let chosen = t!(
        "settings_line",
        entries = settings.entries(),
        shown = settings.shown(),
        images = images,
        text = settings.text_limit_kib(),
        image = settings.image_limit_mib()
    );
    vec![
        state,
        Line::styled(format!(" {chosen}"), Style::new().fg(palette::muted())),
        Line::raw(""),
    ]
}

fn lines(panel: &ClipboardPanel) -> Vec<Line<'static>> {
    let Some(now) = &panel.now else {
        let text = if panel.asked {
            t!("not_running")
        } else {
            t!("empty")
        };
        return vec![Line::styled(
            format!(" {text}"),
            Style::new().fg(palette::muted()),
        )];
    };
    if now.rows.is_empty() {
        return vec![Line::styled(
            format!(" {}", t!("empty")),
            Style::new().fg(palette::muted()),
        )];
    }
    now.rows
        .iter()
        .enumerate()
        .map(|(place, (_, label, image))| {
            let color = if *image {
                palette::accent()
            } else {
                palette::text()
            };
            let mut line = Line::from(vec![Span::styled(
                format!(" {}", clean(label)),
                Style::new().fg(color),
            )]);
            if place == panel.cursor {
                line = line.style(
                    Style::new()
                        .bg(palette::surface())
                        .add_modifier(Modifier::BOLD),
                );
            }
            line
        })
        .collect()
}

fn footer(panel: &ClipboardPanel) -> Line<'static> {
    match &panel.notice {
        Some((text, true)) => Line::styled(format!(" {text}"), Style::new().fg(palette::good())),
        Some((text, false)) => Line::styled(format!(" {text}"), Style::new().fg(palette::bad())),
        None => Line::raw(""),
    }
}

/// A label that came over the bus: no control characters, and not longer than it should be.
fn clean(label: &str) -> String {
    label
        .chars()
        .take(MOST_LABEL)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

#[cfg(test)]
mod tests;
