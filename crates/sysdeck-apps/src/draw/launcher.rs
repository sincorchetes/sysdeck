//! The launcher: a frame with a search line, a rule and the results, one line each, and nothing
//! else. The chosen result is on the surface color, as in a menu.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph},
};
use rust_i18n::t;
use sysdeck_panel::palette;

use super::{footer_notice, pad};
use crate::{
    model::clean,
    panel::{AppsPanel, Row},
};

/// The widest the name of a result is drawn, leaving the rest of the line to what it says.
const NAME_W: usize = 28;
const PROMPT: &str = " ❯ ";

pub fn draw(panel: &mut AppsPanel, frame: &mut Frame, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(palette::accent()));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [search, rule, list, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    frame.render_widget(Paragraph::new(search_line(&panel.filter)), search);
    let line = "─".repeat(usize::from(rule.width));
    frame.render_widget(
        Paragraph::new(line).style(Style::new().fg(palette::muted())),
        rule,
    );
    draw_results(panel, frame, list);
    if let Some(notice) = footer_notice(panel) {
        frame.render_widget(Paragraph::new(notice), foot);
    }
}

fn search_line(filter: &str) -> Line<'static> {
    let mut spans = vec![
        Span::styled(PROMPT, Style::new().fg(palette::accent())),
        Span::styled(clean(filter), Style::new().fg(palette::text())),
        Span::styled(" ", Style::new().add_modifier(Modifier::REVERSED)),
    ];
    if filter.is_empty() {
        spans.push(Span::styled(
            format!(" {}", t!("launcher_hint")),
            Style::new().fg(palette::muted()),
        ));
    }
    Line::from(spans)
}

fn draw_results(panel: &mut AppsPanel, frame: &mut Frame, list: Rect) {
    panel.list_area = list;
    let text = |line: String| Paragraph::new(Line::styled(line, Style::new().fg(palette::muted())));
    if let Some(trouble) = &panel.trouble {
        return frame.render_widget(
            text(format!(" {}", crate::draw::trouble_text(trouble))),
            list,
        );
    }
    if panel.snapshot.is_none() {
        return frame.render_widget(text(format!(" {}", t!("loading"))), list);
    }
    let width = usize::from(list.width);
    let rows = panel.rows();
    if rows.is_empty() {
        panel.row_lines.clear();
        return frame.render_widget(text(format!(" {}", t!("no_apps"))), list);
    }
    let cursor = panel.cursor();
    let lines: Vec<Line<'static>> = rows
        .iter()
        .enumerate()
        .map(|(at, row)| result_line(row, width, at == cursor))
        .collect();
    panel.row_lines = (0..lines.len()).collect();
    panel.scroll.reveal(cursor, usize::from(list.height));
    panel.scroll.show(frame, list, lines);
}

/// ` ★ Name   what it says`, cut to the width, on the surface color when it is the chosen one.
fn result_line(row: &Row, width: usize, chosen: bool) -> Line<'static> {
    let (star, name, says) = match row {
        Row::CustomFav(f) => (true, f.name.clone(), f.command_display()),
        Row::PinnedFav(a) => (true, a.name.clone(), a.summary.clone()),
        Row::Catalog(a) => (false, a.name.clone(), a.summary.clone()),
        Row::Running(u) => (false, u.description.clone(), u.unit.clone()),
    };
    let name_w = NAME_W.min(width.saturating_sub(4) / 2);
    let mark = if star { " ★ " } else { "   " };
    let rest = width.saturating_sub(mark.chars().count() + name_w + 1);
    let (name_style, says_style) = if chosen {
        let base = Style::new().bg(palette::surface());
        (
            base.fg(palette::accent()).add_modifier(Modifier::BOLD),
            base.fg(palette::text()),
        )
    } else {
        (
            Style::new().fg(palette::text()),
            Style::new().fg(palette::muted()),
        )
    };
    let mark_style = if chosen {
        Style::new().bg(palette::surface()).fg(palette::warn())
    } else {
        Style::new().fg(palette::warn())
    };
    Line::from(vec![
        Span::styled(mark, mark_style),
        Span::styled(pad(&clean(&name), name_w), name_style),
        Span::styled(format!(" {}", pad(&clean(&says), rest)), says_style),
    ])
}
