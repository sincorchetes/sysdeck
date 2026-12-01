//! The box over the panel where a bond is made.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Clear, Paragraph},
};
use rust_i18n::t;
use sysdeck_panel::palette;

use crate::{
    bond::Refusal,
    bond_form::{BondForm, Row},
};

const WIDTH: u16 = 64;
const LABEL: usize = 18;

pub fn draw(form: &BondForm, frame: &mut Frame, area: Rect) {
    let lines = body(form);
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
        .title(format!(" {} ", t!("bond_title")))
        .border_style(Style::new().fg(palette::ACCENT));
    frame.render_widget(Clear, rect);
    frame.render_widget(Paragraph::new(lines).block(block), rect);
}

fn body(form: &BondForm) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> = form.rows().iter().map(|r| row(form, *r)).collect();
    lines.push(Line::raw(""));
    lines.push(status(form));
    lines
}

fn row(form: &BondForm, row: Row) -> Line<'static> {
    let focused = form.focus == row;
    let (label, value) = match row {
        Row::Name => (
            t!("bond_field_name").into_owned(),
            if focused {
                format!("{}_", form.name)
            } else {
                form.name.clone()
            },
        ),
        Row::Mode => (
            t!("bond_field_mode").into_owned(),
            format!("\u{2039} {} \u{203a}", form.mode()),
        ),
        Row::Member(at) => {
            let (member, on) = &form.members[at];
            (
                t!("bond_field_member").into_owned(),
                format!("{} {}", if *on { "[x]" } else { "[ ]" }, member.name),
            )
        }
    };
    let style = if focused {
        Style::new()
            .fg(palette::ACCENT)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(palette::TEXT)
    };
    Line::from(vec![
        Span::raw(if focused { "\u{25b8} " } else { "  " }),
        Span::styled(format!("{label:<LABEL$}"), Style::new().fg(palette::MUTED)),
        Span::styled(value, style),
    ])
}

/// The question, the reason it was refused, or the keys.
fn status(form: &BondForm) -> Line<'static> {
    if form.confirming {
        let text = t!("bond_confirm", name = form.name);
        return Line::styled(format!(" {text}"), Style::new().fg(palette::WARN));
    }
    if let Some(refusal) = form.refusal {
        return Line::styled(
            format!(" {}", refusal_text(refusal)),
            Style::new().fg(palette::BAD),
        );
    }
    Line::styled(
        format!(" {}", t!("bond_hint")),
        Style::new().fg(palette::MUTED),
    )
}

pub(crate) fn refusal_text(refusal: Refusal) -> String {
    match refusal {
        Refusal::BadName => t!("bond_bad_name"),
        Refusal::NameTaken => t!("bond_name_taken"),
        Refusal::BadMode => t!("bond_bad_mode"),
        Refusal::NoMembers => t!("bond_no_members"),
        Refusal::TooManyMembers => t!("bond_too_many"),
    }
    .into_owned()
}

#[cfg(test)]
mod tests;
