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
/// The width of a box that shows every value whole.
const WIDE: u16 = 100;

pub(crate) fn draw(form: &OptionForm, frame: &mut Frame, area: Rect) {
    let label = form
        .rows
        .iter()
        .map(|row| row.label.chars().count())
        .max()
        .unwrap_or(0)
        + 2;
    let width = if form.whole { WIDE } else { WIDTH }.min(area.width);
    // The borders, the mark of the cursor and the labels take the rest.
    let room = usize::from(width).saturating_sub(label + 5).max(1);
    let mut lines: Vec<Line<'static>> = vec![];
    // Where the row under the cursor ends.
    let mut seen = 0;
    for (at, row) in form.rows.iter().enumerate() {
        let focused = at == form.focus;
        lines.extend(row_lines(row, focused, label, room, form.whole));
        if at == form.focus {
            seen = lines.len();
        }
    }
    let foot = [Line::raw(""), status(form)];
    let wanted = u16::try_from(lines.len() + foot.len())
        .unwrap_or(u16::MAX)
        .saturating_add(2);
    let height = wanted.min(area.height);
    let fits = usize::from(height).saturating_sub(foot.len() + 2);
    let above = seen.saturating_sub(fits);
    let mut lines: Vec<Line<'static>> = lines.into_iter().skip(above).take(fits).collect();
    lines.extend(foot);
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

/// A row: its label and its value. A long value is shown whole, over as many lines as it takes,
/// where it is being typed, and shortened in the middle elsewhere.
fn row_lines(
    row: &OptionRow,
    focused: bool,
    label: usize,
    room: usize,
    whole: bool,
) -> Vec<Line<'static>> {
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
        Setting::Fixed(value) => (clean(value), true),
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
    let pieces = if focused || whole {
        cut(&value, room)
    } else {
        vec![shortened(&value, room)]
    };
    pieces
        .into_iter()
        .enumerate()
        .map(|(at, piece)| {
            let (mark, name) = match at {
                0 if focused => ("\u{25b8} ", clean(&row.label)),
                0 => ("  ", clean(&row.label)),
                _ => ("  ", String::new()),
            };
            Line::from(vec![
                Span::raw(mark),
                Span::styled(format!("{name:<label$}"), Style::new().fg(palette::muted())),
                Span::styled(piece, style),
            ])
        })
        .collect()
}

/// The text in pieces of at most `room` characters; at least one.
fn cut(text: &str, room: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return vec![String::new()];
    }
    chars.chunks(room).map(|c| c.iter().collect()).collect()
}

/// The text, or its start and its end with an ellipsis between, in at most `room` characters.
fn shortened(text: &str, room: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= room {
        return text.to_owned();
    }
    let kept = room.saturating_sub(1);
    let head: String = chars[..kept / 2].iter().collect();
    let tail: String = chars[chars.len() - (kept - kept / 2)..].iter().collect();
    format!("{head}\u{2026}{tail}")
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
