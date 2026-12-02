//! Draws the prompt for a limit over the work area: what the unit is limited to now, the
//! line being typed, and what is wrong with it or the question to confirm it.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::Line,
};
use rust_i18n::t;
use sysdeck_core::limit::{Limit, LimitError, LimitKind};
use sysdeck_panel::{human_bytes, palette};

use crate::{
    limit_prompt::{LimitPrompt, LimitStep},
    menu_draw, unit_name,
    unit_text::limit_words,
};

/// Shown where a limit is not set.
const NOT_SET: &str = "-";

pub fn draw(frame: &mut Frame, area: Rect, prompt: &LimitPrompt) {
    let title = t!(
        "limit_prompt.title",
        name = unit_name::pretty(&prompt.target.name)
    )
    .into_owned();
    menu_draw::show(frame, area, title, lines(prompt));
}

fn lines(prompt: &LimitPrompt) -> Vec<Line<'static>> {
    let muted = Style::new().fg(palette::muted());
    let words: Vec<String> = LimitKind::ALL
        .iter()
        .map(|kind| kind_words(*kind))
        .collect();
    let widest = words.iter().map(|w| w.chars().count()).max().unwrap_or(0);
    let mut lines: Vec<Line<'static>> = LimitKind::ALL
        .iter()
        .zip(&words)
        .map(|(kind, words)| {
            let now = value(*kind, prompt.current.of(*kind));
            Line::from(format!(" {:<6} {words:<widest$}  [{now}]", kind.word()))
        })
        .collect();
    lines.push(Line::styled(t!("limit_prompt.hint").into_owned(), muted));
    lines.push(Line::default());
    let cursor = match prompt.step {
        LimitStep::Typing(_) => "▏",
        LimitStep::Confirming(_) => "",
    };
    lines.push(Line::from(format!(" > {}{cursor}", prompt.text)));
    match &prompt.step {
        LimitStep::Typing(None) => {
            lines.push(Line::styled(
                t!("limit_prompt.help_type").into_owned(),
                muted,
            ));
        }
        LimitStep::Typing(Some(error)) => {
            lines.push(Line::styled(
                error_text(error),
                Style::new().fg(palette::bad()),
            ));
            lines.push(Line::styled(
                t!("limit_prompt.help_type").into_owned(),
                muted,
            ));
        }
        LimitStep::Confirming(limit) => {
            lines.push(Line::styled(
                question(prompt, *limit),
                Style::new()
                    .fg(palette::warn())
                    .add_modifier(Modifier::BOLD),
            ));
            lines.push(Line::styled(
                t!("limit_prompt.help_confirm").into_owned(),
                muted,
            ));
        }
    }
    lines
}

/// The value of a limit as it is shown: memory in bytes of a size, the rest as numbers.
fn value(kind: LimitKind, value: Option<u64>) -> String {
    match value {
        None => NOT_SET.to_owned(),
        Some(v) if kind.is_memory() => human_bytes(v),
        Some(v) => v.to_string(),
    }
}

fn kind_words(kind: LimitKind) -> String {
    match kind {
        LimitKind::CpuWeight => t!("limit_prompt.kind.cpu"),
        LimitKind::IoWeight => t!("limit_prompt.kind.io"),
        LimitKind::MemoryMax => t!("limit_prompt.kind.mem"),
        LimitKind::MemoryHigh => t!("limit_prompt.kind.high"),
        LimitKind::TasksMax => t!("limit_prompt.kind.tasks"),
    }
    .into_owned()
}

fn question(prompt: &LimitPrompt, limit: Limit) -> String {
    t!(
        "limit_prompt.confirm",
        what = limit_words(limit),
        name = unit_name::pretty(&prompt.target.name)
    )
    .into_owned()
}

pub(crate) fn error_text(error: &LimitError) -> String {
    match error {
        LimitError::Empty => t!("limit_prompt.error.empty"),
        LimitError::UnknownKind(word) => t!("limit_prompt.error.unknown", word = word),
        LimitError::MissingValue(kind) => t!("limit_prompt.error.missing", kind = kind.word()),
        LimitError::BadValue(text) => t!("limit_prompt.error.bad", text = text),
        LimitError::OutOfRange(kind) => t!("limit_prompt.error.range", kind = kind.word()),
    }
    .into_owned()
}

#[cfg(test)]
mod tests;
