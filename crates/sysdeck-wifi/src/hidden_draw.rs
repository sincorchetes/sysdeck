//! The box over the panel where a hidden network is joined.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Paragraph},
};
use rust_i18n::t;
use sysdeck_panel::palette;
use sysdeck_panel::{Backdrop, click};

use crate::{
    draw::security as security_label,
    hidden::{Field, HiddenForm, Refusal},
    prompt_draw::refused_text,
};

const WIDTH: u16 = 64;
const LABEL: usize = 12;

pub fn draw(form: &HiddenForm, frame: &mut Frame, area: Rect) {
    let lines = body(form);
    let wanted = u16::try_from(lines.len())
        .unwrap_or(u16::MAX)
        .saturating_add(2);
    let (width, height) = (WIDTH.min(area.width), wanted.min(area.height));
    let rect = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    let block = Block::bordered()
        .title(format!(" {} ", t!("hidden_title")))
        .border_style(Style::new().fg(palette::accent()));
    frame.render_widget(Backdrop, rect);
    frame.render_widget(Paragraph::new(lines).block(block), rect);
    let fields = form.fields();
    let focus = fields.iter().position(|f| *f == form.focus).unwrap_or(0);
    let flips = |at: usize| fields[at] == Field::Security;
    click::rows(click::inside(rect), 0, fields.len(), focus, flips);
    if form.refusal.is_none() {
        sysdeck_panel::box_line(frame, rect, fields.len() + 1, &t!("hidden_hint"));
    }
}

fn body(form: &HiddenForm) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> = form.fields().iter().map(|f| row(form, *f)).collect();
    lines.push(Line::raw(""));
    lines.push(match form.refusal {
        Some(refusal) => Line::styled(
            format!(" {}", refusal_text(form, refusal)),
            Style::new().fg(palette::bad()),
        ),
        None => Line::styled(
            format!(" {}", t!("hidden_hint")),
            Style::new().fg(palette::muted()),
        ),
    });
    lines
}

fn row(form: &HiddenForm, field: Field) -> Line<'static> {
    let focused = form.focus == field;
    let cursor = if focused { "_" } else { "" };
    let (label, value) = match field {
        Field::Name => (t!("hidden_field_name"), format!("{}{cursor}", form.name)),
        Field::Security => (
            t!("hidden_field_security"),
            format!("\u{2039} {} \u{203a}", security_label(form.security)),
        ),
        Field::Password => (
            t!("hidden_field_password"),
            format!("{}{cursor}", "*".repeat(form.typed_len())),
        ),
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
            format!("{label:<LABEL$}"),
            Style::new().fg(palette::muted()),
        ),
        Span::styled(value, style),
    ])
}

fn refusal_text(form: &HiddenForm, refusal: Refusal) -> String {
    match refusal {
        Refusal::BadName => t!("hidden_bad_name"),
        Refusal::BadPassword => return refused_text(form.security),
    }
    .into_owned()
}

#[cfg(test)]
mod tests;
