//! The box over the panel where a list of settings is edited.

use crate::Backdrop;
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Paragraph},
};
use rust_i18n::t;

use crate::{
    option_form::{OptionForm, OptionRow, Setting},
    palette,
};

const WIDTH: u16 = 72;

pub(crate) fn draw(form: &OptionForm, frame: &mut Frame, area: Rect) {
    let label = form
        .rows
        .iter()
        .map(|row| row.label.chars().count())
        .max()
        .unwrap_or(0)
        + 2;
    let width = WIDTH.min(area.width);
    let mut lines: Vec<Line<'static>> = form
        .rows
        .iter()
        .enumerate()
        .map(|(at, row)| line(row, at == form.focus, label))
        .collect();
    lines.push(Line::raw(""));
    lines.push(status(form));
    let wanted = u16::try_from(lines.len())
        .unwrap_or(u16::MAX)
        .saturating_add(2);
    let height = wanted.min(area.height);
    let rect = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    let block = Block::bordered()
        .title(format!(" {} ", clean(&form.title)))
        .border_style(Style::new().fg(palette::accent()));
    frame.render_widget(Backdrop, rect);
    frame.render_widget(Paragraph::new(lines).block(block), rect);
}

fn line(row: &OptionRow, focused: bool, label: usize) -> Line<'static> {
    let (value, muted) = match &row.setting {
        Setting::Toggle(on) => (
            choice(&if *on {
                t!("option_on")
            } else {
                t!("option_off")
            }),
            false,
        ),
        Setting::Choice { options, at } => (
            choice(&clean(options.get(*at).map_or("", String::as_str))),
            false,
        ),
        Setting::Text { value, empty, .. } if value.is_empty() && !focused => (clean(empty), true),
        Setting::Text { value, hidden, .. } => {
            let cursor = if focused { "_" } else { "" };
            let shown = if *hidden {
                "*".repeat(value.chars().count())
            } else {
                clean(value)
            };
            (format!("{shown}{cursor}"), false)
        }
    };
    let style = if focused {
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD)
    } else if muted {
        Style::new().fg(palette::muted())
    } else {
        Style::new().fg(palette::text())
    };
    Line::from(vec![
        Span::raw(if focused { "\u{25b8} " } else { "  " }),
        Span::styled(
            format!("{:<label$}", clean(&row.label)),
            Style::new().fg(palette::muted()),
        ),
        Span::styled(value, style),
    ])
}

fn choice(name: &str) -> String {
    format!("\u{2039} {name} \u{203a}")
}

fn status(form: &OptionForm) -> Line<'static> {
    let (text, color) = if let Some(question) = &form.question {
        (question.clone(), palette::warn())
    } else if let Some(reason) = &form.refusal {
        (reason.clone(), palette::bad())
    } else {
        let hint = form.hint.clone();
        (
            hint.unwrap_or_else(|| t!("option_hint").into_owned()),
            palette::muted(),
        )
    };
    Line::styled(format!(" {}", clean(&text)), Style::new().fg(color))
}

/// Text that comes from a profile or from the user is not trusted on a terminal: control
/// characters (which could move the cursor or start an escape sequence) are replaced.
fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

#[cfg(test)]
mod tests;
