//! The box over the panel where a bond is made.

use crossterm::event::KeyCode;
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
    bond::Refusal,
    bond_form::{BondForm, Row},
};

const WIDTH: u16 = 64;
const LABEL: usize = 18;

pub fn draw(form: &BondForm, frame: &mut Frame, area: Rect) {
    let width = WIDTH.min(area.width);
    let lines = body(form, usize::from(width.saturating_sub(2)));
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
        .title(format!(" {} ", t!("bond_title")))
        .border_style(Style::new().fg(palette::accent()));
    frame.render_widget(Backdrop, rect);
    frame.render_widget(Paragraph::new(lines).block(block), rect);
    click_rows(form, rect);
}

/// A click on a row moves the cursor to it, and on the mode or a member also changes it.
fn click_rows(form: &BondForm, rect: Rect) {
    if form.confirming {
        return;
    }
    let rows = form.rows();
    let focus = rows.iter().position(|r| *r == form.focus).unwrap_or(0);
    let inside = click::inside(rect);
    for (at, row) in rows.iter().enumerate() {
        let Ok(line) = u16::try_from(at) else { break };
        if line >= inside.height {
            break;
        }
        let mut keys = click::moves(focus, at);
        match row {
            Row::Name => {}
            Row::Mode => keys.push(KeyCode::Right),
            Row::Member(_) => keys.push(KeyCode::Char(' ')),
        }
        if keys.is_empty() {
            continue;
        }
        click::add(
            Rect {
                y: inside.y + line,
                height: 1,
                ..inside
            },
            keys,
        );
    }
}

fn body(form: &BondForm, inner: usize) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> = form.rows().iter().map(|r| row(form, *r)).collect();
    lines.push(Line::raw(""));
    lines.extend(status(form, inner));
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

/// The question, the reason it was refused, or the keys, wrapped to the box.
fn status(form: &BondForm, inner: usize) -> Vec<Line<'static>> {
    let (text, color) = if form.confirming {
        (
            t!("bond_confirm", name = form.name).into_owned(),
            palette::warn(),
        )
    } else if let Some(refusal) = form.refusal {
        (refusal_text(refusal), palette::bad())
    } else {
        (t!("bond_hint").into_owned(), palette::muted())
    };
    wrap(&text, inner.saturating_sub(1))
        .into_iter()
        .map(|line| Line::styled(format!(" {line}"), Style::new().fg(color)))
        .collect()
}

/// Breaks `text` at spaces into lines of at most `width` characters (a longer word
/// keeps a line of its own).
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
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
