//! The box over the panel where the hotspot of this machine is set up.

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
    hotspot::{FIELDS, Field, HotspotForm, Refusal},
    model::HotspotBand,
    prompt_draw::refused_text,
};

const WIDTH: u16 = 66;
const LABEL: usize = 14;

pub fn draw(form: &HotspotForm, frame: &mut Frame, area: Rect) {
    let mut lines: Vec<Line<'static>> = FIELDS.iter().map(|f| row(form, *f)).collect();
    lines.push(Line::raw(""));
    lines.push(status(form));
    let width = WIDTH.min(area.width);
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
        .title(format!(" {} ", t!("hotspot_title")))
        .border_style(Style::new().fg(palette::accent()));
    frame.render_widget(Backdrop, rect);
    frame.render_widget(Paragraph::new(lines).block(block), rect);
    let focus = FIELDS.iter().position(|f| *f == form.focus).unwrap_or(0);
    let flips = |at: usize| matches!(FIELDS[at], Field::Security | Field::Band);
    click::rows(click::inside(rect), 0, FIELDS.len(), focus, flips);
    if form.refusal.is_none() {
        sysdeck_panel::box_line(frame, rect, FIELDS.len() + 1, &t!("hotspot_hint"));
    }
}

fn row(form: &HotspotForm, field: Field) -> Line<'static> {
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
        Field::Band => (
            t!("settings_band"),
            format!("\u{2039} {} \u{203a}", band(form.band)),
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

fn band(band: HotspotBand) -> &'static str {
    match band {
        HotspotBand::Ghz24 => "2.4 GHz",
        HotspotBand::Ghz5 => "5 GHz",
    }
}

fn status(form: &HotspotForm) -> Line<'static> {
    match form.refusal {
        Some(Refusal::BadName) => Line::styled(
            format!(" {}", t!("hidden_bad_name")),
            Style::new().fg(palette::bad()),
        ),
        Some(Refusal::BadPassword) => Line::styled(
            format!(" {}", refused_text(form.security)),
            Style::new().fg(palette::bad()),
        ),
        None => Line::styled(
            format!(" {}", t!("hotspot_hint")),
            Style::new().fg(palette::muted()),
        ),
    }
}

#[cfg(test)]
mod tests;
