//! The box over the panel where passwords are typed.

use crate::Backdrop;
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Paragraph},
};
use rust_i18n::t;

use crate::{click, palette, secret_form::SecretForm};

const WIDTH: u16 = 64;
const LABEL: usize = 24;

pub(crate) fn draw(form: &SecretForm, frame: &mut Frame, area: Rect) {
    let lines = body(form);
    // The line of keys is the last one.
    let last = lines.len() - 1;
    let wanted = u16::try_from(lines.len())
        .unwrap_or(u16::MAX)
        .saturating_add(2);
    let width = WIDTH.min(area.width);
    let height = wanted.min(area.height);
    let rect = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    let block = Block::bordered()
        .title(format!(" {} ", t!("secret_title", name = form.name)))
        .border_style(Style::new().fg(palette::accent()));
    frame.render_widget(Backdrop, rect);
    frame.render_widget(Paragraph::new(lines).block(block), rect);
    let first = form.message.as_ref().map_or(0, |_| 2);
    click::rows(
        click::inside(rect),
        first,
        form.keys.len(),
        form.focus,
        |_| false,
    );
    if !form.missing {
        crate::box_line(frame, rect, last, &t!("secret_hint"));
    }
}

fn body(form: &SecretForm) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    if let Some(message) = &form.message {
        lines.push(Line::styled(
            format!(" {message}"),
            Style::new().fg(palette::text()),
        ));
        lines.push(Line::raw(""));
    }
    lines.extend((0..form.keys.len()).map(|at| row(form, at)));
    lines.push(Line::raw(""));
    lines.push(status(form));
    lines
}

fn row(form: &SecretForm, at: usize) -> Line<'static> {
    let focused = form.focus == at;
    let stars = "*".repeat(form.typed(at));
    let value = if focused { format!("{stars}_") } else { stars };
    let style = if focused {
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(palette::text())
    };
    let label = format!("{:<LABEL$}", label(&form.keys[at]));
    Line::from(vec![
        Span::raw(if focused { "\u{25b8} " } else { "  " }),
        Span::styled(label, Style::new().fg(palette::muted())),
        Span::styled(value, style),
    ])
}

/// What the secret is, in words: the names a connection gives them are for programs.
pub(crate) fn label(key: &str) -> String {
    match key {
        "password" | "psk" | "leap-password" => t!("secret_password"),
        "private-key" => t!("secret_private_key"),
        "cert-pass" | "private-key-password" | "phase2-private-key-password" => {
            t!("secret_certificate_password")
        }
        "pin" => t!("secret_pin"),
        other if other.starts_with("wep-key") => t!("secret_wep_key"),
        other => other.to_owned().into(),
    }
    .into_owned()
}

fn status(form: &SecretForm) -> Line<'static> {
    if form.missing {
        return Line::styled(
            format!(" {}", t!("secret_missing")),
            Style::new().fg(palette::bad()),
        );
    }
    Line::styled(
        format!(" {}", t!("secret_hint")),
        Style::new().fg(palette::muted()),
    )
}

#[cfg(test)]
mod tests;
