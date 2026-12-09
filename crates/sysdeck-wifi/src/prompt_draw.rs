//! The box over the panel where the user types the password of a network.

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

use crate::{model::Security, prompt::Prompt};

const WIDTH: u16 = 58;
const HEIGHT: u16 = 7;
/// The line of keys: the question, a gap, the typed password and the line of a refusal come first.
const HINT_ROW: usize = 4;

pub fn draw(prompt: &Prompt, frame: &mut Frame, area: Rect) {
    let width = WIDTH.min(area.width);
    let height = HEIGHT.min(area.height);
    let rect = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    let title = format!(" {} ", t!("join_title", name = prompt.network));
    let block = Block::bordered()
        .title(title)
        .border_style(Style::new().fg(palette::accent()));
    frame.render_widget(Backdrop, rect);
    frame.render_widget(Paragraph::new(body(prompt)).block(block), rect);
    sysdeck_panel::box_line(frame, rect, HINT_ROW, &t!("hint_input"));
}

/// Why a password or key was not accepted, in the terms of the security it is for.
pub fn refused_text(security: Security) -> String {
    match security {
        Security::Wep => t!("wep_refused"),
        _ => t!("password_refused"),
    }
    .into_owned()
}

fn body(prompt: &Prompt) -> Vec<Line<'static>> {
    let hidden = "*".repeat(prompt.typed_len());
    let refusal = if prompt.refused {
        Line::styled(
            format!(" {}", refused_text(prompt.security())),
            Style::new().fg(palette::bad()),
        )
    } else {
        Line::raw("")
    };
    vec![
        Line::styled(
            format!(" {}", t!("password_ask")),
            Style::new().fg(palette::text()),
        ),
        Line::raw(""),
        Line::styled(
            format!("  > {hidden}_"),
            Style::new()
                .fg(palette::accent())
                .add_modifier(Modifier::BOLD),
        ),
        refusal,
        Line::styled(
            format!(" {}", t!("hint_input")),
            Style::new().fg(palette::muted()),
        ),
    ]
}

#[cfg(test)]
mod tests;
