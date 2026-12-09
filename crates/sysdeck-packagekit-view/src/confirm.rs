//! The question before a change: what it would do, in a box over the panel.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::Line,
    widgets::{Block, Paragraph},
};
use rust_i18n::t;
use sysdeck_packagekit::Plan;
use sysdeck_panel::Backdrop;
use sysdeck_panel::palette;

const WIDTH: u16 = 72;
/// Most names of what would be removed that are written out.
const NAMED: usize = 8;

/// What each panel says in its own words around the plan.
pub struct Question {
    pub title: String,
    pub question: String,
    /// Lines to be read before answering, each on its own.
    pub details: Vec<String>,
    /// Something to be warned about, such as the restart it asks for.
    pub warning: Option<String>,
    pub hint: String,
}

pub fn draw_confirm(frame: &mut Frame, area: Rect, question: &Question, plan: Option<&Plan>) {
    let colored = |text: String, color| Line::styled(format!(" {text}"), Style::new().fg(color));
    let mut lines = vec![
        Line::styled(
            format!(" {}", question.question),
            Style::new()
                .fg(palette::text())
                .add_modifier(Modifier::BOLD),
        ),
        Line::raw(""),
    ];
    lines.extend(
        question
            .details
            .iter()
            .map(|d| colored(d.clone(), palette::text())),
    );
    // Nothing is said of a change that cannot be simulated.
    if let Some(plan) = plan {
        lines.push(colored(counts(plan), palette::text()));
        if !plan.removing.is_empty() {
            lines.push(colored(removed(plan), palette::warn()));
        }
        if plan.is_empty() {
            lines.push(colored(
                t!("confirm_nothing").into_owned(),
                palette::muted(),
            ));
        }
    }
    if let Some(warning) = &question.warning {
        lines.push(colored(warning.clone(), palette::warn()));
    }
    lines.push(Line::raw(""));
    lines.push(colored(question.hint.clone(), palette::muted()));

    let width = WIDTH.min(area.width);
    // Broken here and not while drawing, so the box is exactly as tall as what it holds and the
    // keys that answer are never pushed out of it.
    let lines = broken(lines, usize::from(width.saturating_sub(2)));
    let height = u16::try_from(lines.len() + 2)
        .unwrap_or(u16::MAX)
        .min(area.height);
    let rect = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    let block = Block::bordered()
        .title(format!(" {} ", question.title))
        .border_style(Style::new().fg(palette::accent()));
    let keys_row = lines.len().saturating_sub(1);
    frame.render_widget(Backdrop, rect);
    frame.render_widget(Paragraph::new(lines).block(block), rect);
    // The keys that answer are the last line, which can be clicked.
    sysdeck_panel::box_line(frame, rect, keys_row, &question.hint);
}

/// The lines, each cut to `width` columns at a space where there is one. What follows a cut is
/// indented like the first.
fn broken(lines: Vec<Line<'static>>, width: usize) -> Vec<Line<'static>> {
    let room = width.saturating_sub(1).max(1);
    let mut out = vec![];
    for line in lines {
        let style = line.style;
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        let mut rest: Vec<char> = text.trim().chars().collect();
        loop {
            let cut = if rest.len() <= room {
                rest.len()
            } else {
                rest[..=room]
                    .iter()
                    .rposition(|c| *c == ' ')
                    .filter(|at| *at > 0)
                    .unwrap_or(room)
            };
            let piece: String = rest.drain(..cut).collect();
            out.push(Line::styled(format!(" {piece}"), style));
            let spaces = rest.iter().take_while(|c| **c == ' ').count();
            rest.drain(..spaces);
            if rest.is_empty() {
                break;
            }
        }
    }
    out
}

fn counts(plan: &Plan) -> String {
    let mut text = t!(
        "confirm_plan",
        updating = plan.updating,
        installing = plan.installing,
        removing = plan.removing.len()
    )
    .into_owned();
    if plan.downgrading > 0 {
        text.push_str(&t!("confirm_downgrading", count = plan.downgrading));
    }
    text
}

fn removed(plan: &Plan) -> String {
    let names: Vec<&str> = plan
        .removing
        .iter()
        .take(NAMED)
        .map(String::as_str)
        .collect();
    let more = plan.removing.len() - names.len();
    let mut text = t!("confirm_removing", names = names.join(", ")).into_owned();
    if more > 0 {
        text.push_str(&t!("confirm_more", count = more));
    }
    text
}

#[cfg(test)]
mod tests;
