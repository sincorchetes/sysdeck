//! The box over the panel where the user answers what BlueZ asks while pairing.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::Line,
    widgets::{Block, Paragraph},
};
use rust_i18n::t;
use sysdeck_panel::Backdrop;
use sysdeck_panel::palette;

use crate::prompt::{Kind, PASSKEY_DIGITS, Prompt};

const WIDTH: u16 = 58;

pub fn draw(prompt: &Prompt, frame: &mut Frame, area: Rect) {
    let lines = body(prompt);
    let height = u16::try_from(lines.len())
        .unwrap_or(u16::MAX)
        .saturating_add(2);
    let rect = centered(area, WIDTH, height);
    let title = format!(" {} ", t!("pair_title", name = prompt.device));
    let block = Block::bordered()
        .title(title)
        .border_style(Style::new().fg(palette::accent()));
    // The last line is always the keys that answer.
    let keys_row = lines.len().saturating_sub(1);
    let keys: String = lines
        .last()
        .map(|line| line.spans.iter().map(|s| s.content.as_ref()).collect())
        .unwrap_or_default();
    frame.render_widget(Backdrop, rect);
    frame.render_widget(Paragraph::new(lines).block(block), rect);
    sysdeck_panel::box_line(frame, rect, keys_row, &keys);
}

/// A box of this size in the middle of `area`, or all of `area` if it is smaller.
fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}

fn body(prompt: &Prompt) -> Vec<Line<'static>> {
    match &prompt.kind {
        Kind::Confirm(number) => vec![
            text(t!("pair_confirm")),
            Line::raw(""),
            code(format!("{number:06}")),
            Line::raw(""),
            hint(t!("hint_yes_no")),
        ],
        Kind::Authorize => vec![
            text(t!("pair_authorize", name = prompt.device)),
            Line::raw(""),
            hint(t!("hint_yes_no")),
        ],
        Kind::Pin(typed) => asking(t!("pair_pin"), typed),
        Kind::Passkey(typed) => asking(t!("pair_passkey"), typed),
        Kind::ShowPin(pin) => vec![
            text(t!("pair_show_pin")),
            Line::raw(""),
            code(pin.clone()),
            Line::raw(""),
            hint(t!("hint_cancel")),
        ],
        Kind::ShowPasskey { passkey, entered } => vec![
            text(t!("pair_show_passkey")),
            Line::raw(""),
            code(format!("{passkey:06}")),
            Line::styled(
                format!(
                    "  {}",
                    t!("pair_progress", entered = entered, total = PASSKEY_DIGITS)
                ),
                Style::new().fg(palette::muted()),
            ),
            Line::raw(""),
            hint(t!("hint_cancel")),
        ],
    }
}

/// A question with a place to type the answer.
fn asking(question: impl AsRef<str>, typed: &str) -> Vec<Line<'static>> {
    vec![
        text(question),
        Line::raw(""),
        Line::styled(
            format!("  > {typed}_"),
            Style::new()
                .fg(palette::accent())
                .add_modifier(Modifier::BOLD),
        ),
        Line::raw(""),
        hint(t!("hint_input")),
    ]
}

fn text(text: impl AsRef<str>) -> Line<'static> {
    Line::styled(
        format!(" {}", text.as_ref()),
        Style::new().fg(palette::text()),
    )
}

fn code(code: String) -> Line<'static> {
    Line::styled(
        format!("    {code}"),
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD),
    )
}

fn hint(text: impl AsRef<str>) -> Line<'static> {
    Line::styled(
        format!(" {}", text.as_ref()),
        Style::new().fg(palette::muted()),
    )
}

#[cfg(test)]
mod tests;
