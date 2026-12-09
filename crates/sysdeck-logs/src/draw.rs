//! Drawing the Logs panel: the filters, the entries, and the fields of the one that is open.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_core::system_settings::utc_text;
use sysdeck_panel::palette;

use crate::{
    model::{Boot, Entry, Priority, Trouble},
    panel::{Asking, LogsPanel, State, describe_level, describe_window},
};

pub fn draw(panel: &mut LogsPanel, frame: &mut Frame, area: Rect) {
    if let Some(entry) = panel.detail.clone() {
        draw_detail(panel, frame, area, &entry);
        return;
    }
    let [head, body, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(header(panel)), head);
    frame.render_widget(Paragraph::new(footer(panel)), foot);
    match &panel.state {
        State::Idle | State::Loading => {
            frame.render_widget(Paragraph::new(muted(&t!("loading"))), body);
        }
        State::Failed(trouble) => {
            frame.render_widget(Paragraph::new(trouble_lines(trouble)), body);
        }
        State::Ready if panel.entries.is_empty() => {
            frame.render_widget(Paragraph::new(muted(&t!("nothing"))), body);
        }
        State::Ready => {
            let width = usize::from(body.width);
            let lines: Vec<Line> = panel
                .entries
                .iter()
                .enumerate()
                .map(|(at, e)| row(e, at == panel.selected, width))
                .collect();
            panel
                .scroll
                .reveal(panel.selected, usize::from(body.height));
            panel.scroll.show_list(frame, body, lines, panel.selected);
        }
    }
    match &panel.asking {
        Some(Asking::Unit(picker)) => picker.draw(frame, area),
        Some(Asking::Text(form) | Asking::Export(form)) => form.draw(frame, area),
        Some(Asking::Range(range)) => range.draw(frame, area),
        None => {}
    }
}

fn header(panel: &LogsPanel) -> Line<'static> {
    let f = &panel.filter;
    let mut parts = vec![
        t!("filter_priority", level = describe_level(f.level)).into_owned(),
        t!(
            "filter_unit",
            unit = f.unit.clone().unwrap_or_else(|| t!("any").into_owned())
        )
        .into_owned(),
        match f.boot {
            Boot::Current => t!("boot_current").into_owned(),
            Boot::All => t!("boot_all").into_owned(),
        },
        if f.range.is_open() {
            t!("filter_since", window = describe_window(f.window)).into_owned()
        } else {
            let end = |moment: Option<u64>| {
                moment.map_or_else(
                    || "...".to_owned(),
                    |m| utc_text(m).chars().take(16).collect(),
                )
            };
            t!(
                "filter_range",
                from = end(f.range.since),
                to = end(f.range.until)
            )
            .into_owned()
        },
    ];
    if let Some(text) = &f.text {
        parts.push(t!("filter_text", text = text).into_owned());
    }
    parts.push(t!("utc").into_owned());
    if panel.follow {
        parts.push(t!("following").into_owned());
    }
    muted(&parts.join("  \u{b7}  "))
}

fn footer(panel: &LogsPanel) -> Line<'static> {
    if let Some((text, good)) = &panel.notice {
        let color = if *good {
            palette::good()
        } else {
            palette::bad()
        };
        // A path is the user's own text, but nothing with a control character is drawn.
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        return Line::styled(text, Style::new().fg(color));
    }
    if panel.loading_older {
        return muted(&t!("loading_older"));
    }
    if let Some(time) = panel.searched_to {
        return Line::styled(
            t!("search_stopped", time = utc_text(time)).into_owned(),
            Style::new().fg(palette::warn()),
        );
    }
    if panel.state == State::Ready && panel.exhausted && !panel.entries.is_empty() {
        return muted(&t!("start_reached"));
    }
    if panel.state == State::Ready && !panel.entries.is_empty() {
        return muted(&t!(
            "position",
            at = panel.selected + 1,
            all = panel.entries.len()
        ));
    }
    Line::raw("")
}

fn trouble_lines(trouble: &Trouble) -> Vec<Line<'static>> {
    match trouble {
        Trouble::Unreadable => vec![
            Line::styled(
                t!("unreadable").into_owned(),
                Style::new().fg(palette::bad()),
            ),
            Line::raw(""),
            muted(&t!("unreadable_why")),
        ],
        Trouble::Other(reason) => vec![Line::styled(
            t!("failed", error = reason).into_owned(),
            Style::new().fg(palette::bad()),
        )],
    }
}

fn priority_color(priority: Priority) -> Color {
    match priority.0 {
        0..=3 => palette::bad(),
        4 => palette::warn(),
        7 => palette::muted(),
        _ => palette::text(),
    }
}

/// `MM-DD HH:MM:SS` of a moment in UTC.
fn short_time(usec: u64) -> String {
    utc_text(usec).chars().skip(5).take(14).collect()
}

fn row(entry: &Entry, selected: bool, width: usize) -> Line<'static> {
    let color = priority_color(entry.priority);
    let source = match entry.pid {
        Some(pid) => format!("{}[{pid}]", entry.source),
        None => entry.source.clone(),
    };
    let fixed = 14 + 2 + 6 + 2 + 24 + 2;
    let message: String = entry
        .message
        .chars()
        .take(width.saturating_sub(fixed).max(10))
        .collect();
    let line = Line::from(vec![
        Span::styled(
            format!("{}  ", short_time(entry.time)),
            Style::new().fg(palette::muted()),
        ),
        Span::styled(
            format!("{:<6}", entry.priority.word()),
            Style::new().fg(color),
        ),
        Span::styled(
            format!("  {:<24}", source.chars().take(24).collect::<String>()),
            Style::new().fg(palette::accent()),
        ),
        Span::styled(format!("  {message}"), Style::new().fg(color)),
    ]);
    if selected {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    }
}

fn draw_detail(panel: &mut LogsPanel, frame: &mut Frame, area: Rect, entry: &Entry) {
    let [head, body] = Layout::vertical([Constraint::Length(2), Constraint::Min(0)]).areas(area);
    let title = Line::styled(
        format!("{}  {}", utc_text(entry.time), entry.priority.word()),
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD),
    );
    frame.render_widget(Paragraph::new(vec![title, muted(&t!("detail_hint"))]), head);
    let name_width = entry
        .fields
        .iter()
        .map(|(n, _)| n.chars().count())
        .max()
        .unwrap_or(0)
        .min(32);
    let lines: Vec<Line> = entry
        .fields
        .iter()
        .map(|(name, value)| {
            Line::from(vec![
                Span::styled(
                    format!(
                        "{:<w$}  ",
                        name.chars().take(32).collect::<String>(),
                        w = name_width
                    ),
                    Style::new().fg(palette::muted()),
                ),
                Span::styled(value.clone(), Style::new().fg(palette::text())),
            ])
        })
        .collect();
    panel.detail_scroll.show(frame, body, lines);
}

fn muted(text: &str) -> Line<'static> {
    Line::styled(text.to_owned(), Style::new().fg(palette::muted()))
}

#[cfg(test)]
mod tests;
