//! Draws the password prompt in the middle of the screen, over everything else.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::Line,
    widgets::{Block, BorderType, Borders, Paragraph, Wrap},
};
use rust_i18n::t;
use sysdeck_panel::Backdrop;
use sysdeck_panel::palette;

use crate::prompt::{Prompt, Request};

const MAX_WIDTH: u16 = 70;
/// Space left between the prompt and the edges of a small terminal.
const MARGIN: u16 = 4;
const BORDER: u16 = 2;
const MASK: char = '•';
const CURSOR: char = '▏';

pub fn draw(frame: &mut Frame, prompt: &Prompt) {
    let Some(request) = prompt.request() else {
        return;
    };
    let screen = frame.area();
    let width = screen.width.saturating_sub(MARGIN).min(MAX_WIDTH);
    let lines = lines(request);
    let height = (wrapped_height(&lines, width.saturating_sub(BORDER)) + BORDER).min(screen.height);
    let area = centered(screen, width, height);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(palette::accent()))
        .title(t!("auth.title").into_owned())
        .style(Style::new().bg(palette::surface()).fg(palette::text()));
    frame.render_widget(Backdrop, area);
    frame.render_widget(
        Paragraph::new(lines)
            .block(block)
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn lines(request: &Request) -> Vec<Line<'static>> {
    let challenge = &request.challenge;
    let what = match challenge.message.as_str() {
        "" => challenge.action_id.clone(),
        message => message.to_owned(),
    };
    let muted = Style::new().fg(palette::muted());
    let mut lines = vec![
        Line::styled(what, Style::new().add_modifier(Modifier::BOLD)),
        Line::styled(
            t!("auth.as_user", user = challenge.user).into_owned(),
            muted,
        ),
        Line::default(),
    ];
    for notice in &request.notices {
        let color = if notice.error {
            palette::bad()
        } else {
            palette::muted()
        };
        lines.push(Line::styled(notice.text.clone(), Style::new().fg(color)));
    }
    if let Some(count) = request.attempts_left {
        lines.push(Line::styled(
            t!("auth.attempts_left", count = count).into_owned(),
            Style::new().fg(palette::warn()),
        ));
    }
    lines.push(match &request.question {
        Some(question) => {
            let typed = if question.echo {
                request.typed.expose().to_owned()
            } else {
                MASK.to_string().repeat(request.typed.count())
            };
            Line::from(format!("{}{typed}{CURSOR}", question.text))
        }
        None => Line::styled(t!("auth.waiting").into_owned(), muted),
    });
    lines.push(Line::default());
    lines.push(Line::styled(t!("auth.help").into_owned(), muted));
    lines
}

/// How many rows the lines take once wrapped to `width` columns.
fn wrapped_height(lines: &[Line], width: u16) -> u16 {
    let width = usize::from(width.max(1));
    let rows: usize = lines
        .iter()
        .map(|line| line.width().div_ceil(width).max(1))
        .sum();
    u16::try_from(rows).unwrap_or(u16::MAX)
}

fn centered(screen: Rect, width: u16, height: u16) -> Rect {
    Rect {
        x: screen.x + (screen.width - width) / 2,
        y: screen.y + (screen.height - height) / 2,
        width,
        height,
    }
}

#[cfg(test)]
mod tests;
