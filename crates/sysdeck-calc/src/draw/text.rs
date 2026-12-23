//! The calculator on the screen: the line being typed, what it gives, and what was calculated. The
//! scientific view adds the bases of a whole number, the unit of the angles, the memory, and the
//! functions that can be typed.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_panel::palette;

use crate::Angle;
use crate::messages::error_text;
use crate::state::{Calculator, View};

pub(super) fn draw(frame: &mut Frame, area: Rect, calculator: &Calculator) {
    frame.render_widget(Paragraph::new(lines(calculator, area.height)), area);
}

pub(super) fn muted(text: String) -> Line<'static> {
    Line::styled(text, Style::new().fg(palette::muted()))
}

/// All the lines, no more than `height`.
fn lines(calculator: &Calculator, height: u16) -> Vec<Line<'static>> {
    let scientific = calculator.view() == View::Scientific;
    let mut lines = vec![typed(calculator), answer(calculator)];
    if scientific {
        lines.push(bases(calculator));
    }
    lines.push(muted(t!("operators").into_owned()));
    if scientific {
        lines.push(muted(t!("functions").into_owned()));
        lines.push(status(calculator));
    }
    lines.push(Line::raw(""));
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
pub(super) fn typed(calculator: &Calculator) -> Line<'static> {
    Line::from(vec![
        Span::styled("> ", Style::new().fg(palette::accent())),
        Span::styled(
            calculator.input().to_owned(),
            Style::new().fg(palette::text()),
        ),
        Span::styled(" ", Style::new().add_modifier(Modifier::REVERSED)),
    ])
}

/// What the line gives: the mistake of the last `Enter`, or what was copied, or the result so far,
/// or the result of the last `Enter`.
pub(super) fn answer(calculator: &Calculator) -> Line<'static> {
    if let Some(error) = calculator.error() {
        return Line::styled(error_text(error), Style::new().fg(palette::bad()));
    }
    if let Some(text) = calculator.copied() {
        return muted(t!("copied", text = text).into_owned());
    }
    // The result so far, or else what the last `Enter` gave, which stays until something is typed.
    match calculator
        .live()
        .or_else(|| calculator.on_show().map(str::to_owned))
    {
        Some(shown) => Line::styled(format!("= {shown}"), Style::new().fg(palette::good())),
        None => Line::raw(""),
    }
}

/// The result, if it is a whole number, in the bases of a programmer; a blank line if it is not,
/// so that the lines below do not jump.
pub(super) fn bases(calculator: &Calculator) -> Line<'static> {
    match calculator.bases() {
        Some(radix) => {
            muted(t!("bases", hex = radix.hex, bin = radix.bin, oct = radix.oct).into_owned())
        }
        None => Line::raw(""),
    }
}

/// The view, the unit of the angles, and what is in the memory if there is something.
pub(super) fn status(calculator: &Calculator) -> Line<'static> {
    let mut parts = vec![
        t!("view_scientific").into_owned(),
        angle_name(calculator.angle()),
    ];
    parts.extend(
        calculator
            .memory_shown()
            .map(|value| t!("memory_value", value = value).into_owned()),
    );
    Line::styled(parts.join("  ·  "), Style::new().fg(palette::accent()))
}

fn angle_name(angle: Angle) -> String {
    match angle {
        Angle::Degrees => t!("angle_degrees"),
        Angle::Radians => t!("angle_radians"),
        Angle::Gradians => t!("angle_gradians"),
    }
    .into_owned()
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
