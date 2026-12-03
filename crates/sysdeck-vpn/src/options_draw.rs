//! The box over the panel where the options of a VPN plugin are edited.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Paragraph},
};
use rust_i18n::t;
use sysdeck_core::vpn_options::Invalid;
use sysdeck_panel::Backdrop;
use sysdeck_panel::palette;

use crate::options::{Mode, OptionsForm};

const WIDTH: u16 = 78;
const KEY: usize = 26;
/// Lines of the box that are not options: the border, a blank line and the status.
const FRAME: u16 = 4;

pub fn draw(form: &OptionsForm, frame: &mut Frame, area: Rect) {
    let width = WIDTH.min(area.width);
    let height = area.height.saturating_sub(2).clamp(1, 20);
    let rect = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height.min(area.height)) / 2,
        width,
        height: height.min(area.height),
    };
    let visible = usize::from(rect.height.saturating_sub(FRAME)).max(1);
    let mut lines = rows(form, visible, usize::from(width).saturating_sub(KEY + 6));
    lines.push(Line::raw(""));
    lines.push(status(form));
    let block = Block::bordered()
        .title(format!(" {} ", t!("options_title", name = form.name)))
        .border_style(Style::new().fg(palette::accent()));
    frame.render_widget(Backdrop, rect);
    frame.render_widget(Paragraph::new(lines).block(block), rect);
}

/// The rows that fit, scrolled so the cursor is always in view.
fn rows(form: &OptionsForm, visible: usize, room: usize) -> Vec<Line<'static>> {
    if form.options.is_empty() {
        return vec![Line::styled(
            format!(" {}", t!("options_empty")),
            Style::new().fg(palette::muted()),
        )];
    }
    let first = (form.cursor + 1).saturating_sub(visible);
    form.options
        .iter()
        .enumerate()
        .skip(first)
        .take(visible)
        .map(|(at, (key, value))| row(form, at, key, value, room))
        .collect()
}

fn row(form: &OptionsForm, at: usize, key: &str, value: &str, room: usize) -> Line<'static> {
    let focused = at == form.cursor;
    let shown = match &form.mode {
        Mode::Value(typed) if focused => format!("{}_", clean(typed)),
        _ => clean(value),
    };
    let style = if focused {
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(palette::text())
    };
    Line::from(vec![
        Span::raw(if focused { "\u{25b8} " } else { "  " }),
        Span::styled(
            format!("{:<KEY$}", cut(key, KEY - 1)),
            Style::new().fg(palette::muted()),
        ),
        Span::styled(tail(&shown, room), style),
    ])
}

fn status(form: &OptionsForm) -> Line<'static> {
    if let Some(refusal) = form.refusal {
        return say(&refusal_text(refusal), palette::bad());
    }
    match &form.mode {
        Mode::Browse => say(&t!("options_hint"), palette::muted()),
        Mode::Value(_) => say(&t!("options_hint_value"), palette::muted()),
        Mode::NewKey(typed) => say(&t!("options_new_key", typed = typed), palette::accent()),
        Mode::NewValue { key, typed } => {
            let text = t!("options_new_value", key = key, typed = clean(typed));
            say(&text, palette::accent())
        }
        Mode::Confirm => say(&t!("options_confirm"), palette::warn()),
    }
}

fn say(text: &str, color: ratatui::style::Color) -> Line<'static> {
    Line::styled(format!(" {text}"), Style::new().fg(color))
}

fn refusal_text(refusal: Invalid) -> String {
    match refusal {
        Invalid::Key => t!("options_bad_key"),
        Invalid::Value => t!("options_bad_value"),
        Invalid::TooMany => t!("options_too_many"),
        Invalid::Duplicate => t!("options_duplicate"),
    }
    .into_owned()
}

/// What a plugin or a profile says is untrusted: control characters (which could move the
/// cursor or start an escape sequence) are replaced.
fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

fn cut(text: &str, width: usize) -> String {
    text.chars().take(width).collect()
}

/// The end of `text` when it is longer than `room`, which is where one types.
fn tail(text: &str, room: usize) -> String {
    let length = text.chars().count();
    if length <= room {
        return text.to_owned();
    }
    let kept: String = text.chars().skip(length - room.saturating_sub(1)).collect();
    format!("\u{2026}{kept}")
}

#[cfg(test)]
mod tests;
