//! Draws the menu of signals over the work area.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::Line,
    widgets::{Block, BorderType, Borders, Clear, Paragraph},
};
use rust_i18n::t;
use sysdeck_core::host::signal::Signal;
use sysdeck_panel::palette;

use crate::{
    signal_menu::{SignalMenu, Step},
    signal_text::description,
};

const BORDER: u16 = 2;
/// Space left between the menu and the edges of a small work area.
const MARGIN: u16 = 2;

pub fn draw(frame: &mut Frame, area: Rect, menu: &SignalMenu) {
    let lines = lines(menu);
    let wanted = lines.iter().map(|line| line.width()).max().unwrap_or(0);
    let width = u16::try_from(wanted).unwrap_or(u16::MAX) + BORDER + 1;
    let width = width.min(area.width.saturating_sub(MARGIN));
    let height = (u16::try_from(lines.len()).unwrap_or(u16::MAX) + BORDER).min(area.height);
    let place = centered(area, width, height);
    let title = t!(
        "signal.title",
        pid = menu.target.pid,
        name = menu.target.name
    )
    .into_owned();
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(palette::ACCENT))
        .title(title)
        .style(Style::new().bg(palette::SURFACE).fg(palette::TEXT));
    frame.render_widget(Clear, place);
    frame.render_widget(Paragraph::new(lines).block(block), place);
}

fn lines(menu: &SignalMenu) -> Vec<Line<'static>> {
    let muted = Style::new().fg(palette::MUTED);
    let mut lines: Vec<Line<'static>> = Signal::ALL
        .iter()
        .enumerate()
        .map(|(at, signal)| {
            let text = format!(" {:<8} {}", signal.name(), description(*signal));
            let style = if at == menu.selected {
                Style::new().add_modifier(Modifier::REVERSED)
            } else {
                Style::new()
            };
            Line::styled(text, style)
        })
        .collect();
    lines.push(Line::default());
    match menu.step {
        Step::Choosing => lines.push(Line::styled(t!("signal.help_choose").into_owned(), muted)),
        Step::Confirming(signal) => {
            let question = t!(
                "signal.confirm",
                signal = signal.name(),
                pid = menu.target.pid,
                name = menu.target.name
            );
            lines.push(Line::styled(
                question.into_owned(),
                Style::new().fg(palette::WARN).add_modifier(Modifier::BOLD),
            ));
            lines.push(Line::styled(t!("signal.help_confirm").into_owned(), muted));
        }
    }
    lines
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}

#[cfg(test)]
mod tests;
