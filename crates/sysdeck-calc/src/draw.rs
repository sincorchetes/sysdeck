//! The calculator on the screen: the line being typed, what it gives, and what was calculated.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_panel::palette;

use crate::messages::error_text;
use crate::state::Calculator;

pub fn draw(frame: &mut Frame, area: Rect, calculator: &Calculator) {
    frame.render_widget(Paragraph::new(lines(calculator, area.height)), area);
}

/// All the lines, no more than `height`.
fn lines(calculator: &Calculator, height: u16) -> Vec<Line<'static>> {
    let mut lines = vec![
        typed(calculator),
        answer(calculator),
        Line::styled(
            t!("operators").into_owned(),
            Style::new().fg(palette::muted()),
        ),
        Line::raw(""),
    ];
    if !calculator.history().is_empty() {
        lines.push(Line::styled(
            t!("history_title").into_owned(),
            Style::new()
                .fg(palette::accent())
                .add_modifier(Modifier::BOLD),
        ));
        lines.extend(calculator.history().iter().map(done));
    }
    lines.truncate(usize::from(height));
    lines
}

/// The line being typed, with a block where the next character goes.
fn typed(calculator: &Calculator) -> Line<'static> {
    Line::from(vec![
        Span::styled("> ", Style::new().fg(palette::accent())),
        Span::styled(
            calculator.input().to_owned(),
            Style::new().fg(palette::text()),
        ),
        Span::styled(" ", Style::new().add_modifier(Modifier::REVERSED)),
    ])
}

/// What the line gives: the mistake of the last `Enter`, or the result so far, or what was copied.
fn answer(calculator: &Calculator) -> Line<'static> {
    if let Some(error) = calculator.error() {
        return Line::styled(error_text(error), Style::new().fg(palette::bad()));
    }
    if let Some(text) = calculator.copied() {
        return Line::styled(
            t!("copied", text = text).into_owned(),
            Style::new().fg(palette::muted()),
        );
    }
    match calculator.live() {
        Some(shown) => Line::styled(format!("= {shown}"), Style::new().fg(palette::good())),
        None => Line::raw(""),
    }
}

fn done(entry: &crate::history::Entry) -> Line<'static> {
    Line::from(vec![
        Span::styled(
            format!("  {}", entry.expression),
            Style::new().fg(palette::text()),
        ),
        Span::styled(
            format!("  = {}", entry.shown),
            Style::new().fg(palette::muted()),
        ),
    ])
}

#[cfg(test)]
mod tests;
