//! The question before a change: what it would do, in a box over the panel.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::Line,
    widgets::{Block, Clear, Paragraph, Wrap},
};
use rust_i18n::t;
use sysdeck_packagekit::Plan;
use sysdeck_panel::palette;

const WIDTH: u16 = 72;
/// Most names of what would be removed that are written out.
const NAMED: usize = 8;

/// What each panel says in its own words around the plan.
pub struct Question {
    pub title: String,
    pub question: String,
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
    frame.render_widget(Clear, rect);
    frame.render_widget(
        Paragraph::new(lines).block(block).wrap(Wrap { trim: true }),
        rect,
    );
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
